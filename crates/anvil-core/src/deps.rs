//! Зависимости и данные проекта для Кузницы: офлайн-отчёт по `Cargo.lock`
//! и корневому `Cargo.toml` (прямые зависимости, дубли версий, набор Anvil),
//! одно чтение проекта для карточки (`cargo metadata --locked --offline`,
//! краткий git-снимок, заметки HANDOFF/TODO/SPEC/README) — и явная сетевая
//! проверка ([`check_online`]: `cargo update --dry-run` по crates.io и база
//! RustSec тем же путём, что egui-оболочка в `crates/anvil`).
//! Сеть зовётся только внутри переданного [`OnlineChecker`] и только когда
//! оболочка явно попросила проверку: офлайн-чтения сети не касаются,
//! а в тесты подставляется подмена ([`OnlineChecker`] на фейке).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::meta::Meta;

/// Один пакет из `Cargo.lock`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    pub source: Option<String>,
}

/// Использование набора Anvil из git-зависимости манифеста: тег, если задан,
/// и коммит после `#` (как `KitUse` в egui-оболочке).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KitUse {
    pub tag: Option<String>,
    pub commit: String,
}

/// Одно обновление версии пакета из `cargo update --dry-run` (как в egui).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Change {
    pub name: String,
    pub from: String,
    pub to: String,
    /// Прямая зависимость проекта (остальные обновляются по цепочке).
    pub direct: bool,
}

impl Change {
    /// Совместимо ли с версией в lockfile по правилам cargo (`^`).
    pub fn compatible(&self) -> bool {
        compatible(&self.from, &self.to)
    }
}

/// Совпадение RustSec: запись базы, задевающая версию из `Cargo.lock`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdvisoryHit {
    pub id: String,
    pub package: String,
    pub version: String,
    pub title: String,
    pub url: String,
    /// Пусто — уязвимость; иначе вид предупреждения: `unmaintained`, `unsound`, `notice`.
    pub informational: Option<String>,
    /// В каких версиях исправлено: `>= 1.2.3`. Пусто — исправления нет.
    pub patched: Vec<String>,
}

impl AdvisoryHit {
    pub fn is_vulnerability(&self) -> bool {
        self.informational.is_none() || self.informational.as_deref() == Some("unsound")
    }
}

/// Отчёт по зависимостям одного проекта: офлайн-часть всегда собрана из
/// файлов, сетевая (`updates`/`held`/`advisories`) — только после явной
/// [`check_online`]; до неё поля пусты и `online_checked` ложен.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Когда прочитано (Unix-секунды).
    pub checked: i64,
    /// Все пакеты `Cargo.lock` в порядке файла.
    pub packages: Vec<LockedPackage>,
    /// Прямые зависимости корневого манифеста: имя → версия из lockfile.
    pub direct: BTreeMap<String, String>,
    /// Имена, встреченные в lockfile больше чем в одной версии: имя → версии.
    pub duplicates: Vec<(String, Vec<String>)>,
    /// Набор Anvil, если манифест тянет его из git.
    pub kit: Option<KitUse>,
    /// Почему отчёт не собран (нет/не читается lockfile) или не ответил crates.io.
    pub error: Option<String>,
    /// Что сделает `cargo update`: совместимые обновления (прямые первыми).
    pub updates: Vec<Change>,
    /// Что `cargo update` не тронет: новая мажорная версия или держат требования.
    pub held: Vec<Change>,
    /// Совпадения базы RustSec с пакетами lockfile (уязвимости первыми).
    pub advisories: Vec<AdvisoryHit>,
    /// Сетевая проверка была выполнена (пусть даже с ошибками внутри).
    pub online_checked: bool,
    /// Почему базу RustSec не удалось обновить/прочитать; сверка тогда идёт
    /// по прежнему кешу архива, если он есть.
    pub rustsec_error: Option<String>,
}

impl Report {
    /// Сколько всего пакетов в lockfile.
    pub fn total(&self) -> usize {
        self.packages.len()
    }

    /// Сколько уязвимостей (не предупреждений) в совпадениях RustSec.
    pub fn vulnerabilities(&self) -> usize {
        self.advisories.iter().filter(|h| h.is_vulnerability()).count()
    }

    /// Новые мажорные версии прямых зависимостей: удержанные и несовместимые.
    pub fn majors(&self) -> Vec<&Change> {
        self.held.iter().filter(|c| c.direct && !c.compatible()).collect()
    }
}

/// Сколько внимания у проекта: дубли версий в lockfile, совпадения RustSec,
/// прямые совместимые обновления и новые мажорные версии — для подписи
/// вкладки, как `attention` в egui (`ui/deps.rs`). До сетевой проверки
/// видны только дубли — остальное не выдумывается.
pub fn attention(report: &Report) -> usize {
    report.duplicates.len()
        + report.advisories.len()
        + report.updates.iter().filter(|c| c.direct).count()
        + report.majors().len()
}

/// Пакеты из текста `Cargo.lock`.
pub fn parse_lock(text: &str) -> Vec<LockedPackage> {
    let Ok(doc) = text.parse::<toml::Value>() else { return Vec::new() };
    let Some(packages) = doc.get("package").and_then(toml::Value::as_array) else { return Vec::new() };
    packages
        .iter()
        .filter_map(|p| {
            Some(LockedPackage {
                name: p.get("name")?.as_str()?.to_owned(),
                version: p.get("version")?.as_str()?.to_owned(),
                source: p.get("source").and_then(toml::Value::as_str).map(str::to_owned),
            })
        })
        .collect()
}

/// Имена прямых зависимостей манифеста: таблицы `dependencies` во всех видах
/// (обычные, dev/build, workspace и target-специфичные).
pub fn direct_names(manifest: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Ok(doc) = manifest.parse::<toml::Value>() else { return names };
    collect_dep_tables(&doc, &mut names);
    names
}

fn collect_dep_tables(value: &toml::Value, names: &mut BTreeSet<String>) {
    let toml::Value::Table(table) = value else { return };
    for (key, child) in table {
        if key.ends_with("dependencies")
            && let toml::Value::Table(deps) = child
        {
            names.extend(deps.keys().cloned());
        }
        collect_dep_tables(child, names);
    }
}

/// Совместимость версий по правилам cargo (`^`): 1.2 → 1.9 да, 1.2 → 2.0 нет;
/// для `0.x` совместима только та же минорная ветка, для `0.0.x` — патч.
pub fn compatible(from: &str, to: &str) -> bool {
    let (Ok(a), Ok(b)) = (parse_version(from), parse_version(to)) else { return false };
    match (a.0, a.1) {
        (0, 0) => b.0 == 0 && b.1 == 0 && a.2 == b.2,
        (0, minor) => b.0 == 0 && b.1 == minor,
        (major, _) => b.0 == major,
    }
}

fn parse_version(text: &str) -> Result<(u64, u64, u64), ()> {
    let core = text.trim().trim_start_matches('v').split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.').map(|p| p.parse::<u64>().map_err(|_| ()));
    let major = parts.next().ok_or(())??;
    let minor = parts.next().transpose().ok().flatten().unwrap_or(0);
    let patch = parts.next().transpose().ok().flatten().unwrap_or(0);
    Ok((major, minor, patch))
}

/// Набор Anvil из манифеста: первый `git+…` источник с тегом или коммитом.
pub fn kit_use(manifest: &str) -> Option<KitUse> {
    for segment in manifest.split("git+") {
        let url: String =
            segment.chars().take_while(|c| !matches!(c, '"' | '\'' | ' ' | '\n' | '\r' | ',' | ']')).collect();
        if url.is_empty() || !url.contains("://") {
            continue;
        }
        let (before_hash, commit) = match url.split_once('#') {
            Some((before, after)) if !after.is_empty() && after.chars().all(|c| c.is_ascii_hexdigit()) => {
                (before.to_owned(), after.to_owned())
            }
            _ => (url.clone(), String::new()),
        };
        let tag = before_hash
            .split('?')
            .nth(1)
            .and_then(|q| q.split('&').find_map(|pair| pair.strip_prefix("tag=")))
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
        if tag.is_some() || !commit.is_empty() {
            return Some(KitUse { tag, commit });
        }
    }
    // Табличная форма манифеста: `anvil-ui = { git = "https://github.com/AgitAngst/Anvil", tag = "kit-v…" }`.
    let Some(url_at) = manifest.find("github.com/AgitAngst/Anvil") else { return None };
    let tail = &manifest[url_at..];
    let tag_at = tail.find("tag")?;
    let after = &tail[tag_at + 3..];
    let start = after.find('"')? + 1;
    let tag: String = after[start..].chars().take_while(|c| *c != '"').collect();
    (!tag.is_empty()).then_some(KitUse { tag: Some(tag), commit: String::new() })
}

/// Отчёт по зависимостям проекта: lockfile + корневой манифест с диска.
pub fn report(dir: &Path) -> Report {
    let mut report = Report { checked: crate::i18n::now(), ..Report::default() };
    let lock = match std::fs::read_to_string(dir.join("Cargo.lock")) {
        Ok(text) => text,
        Err(e) => {
            report.error = Some(format!("Cargo.lock: {e}"));
            return report;
        }
    };
    report.packages = parse_lock(&lock);
    let mut by_name: HashMap<String, Vec<String>> = HashMap::new();
    for package in &report.packages {
        by_name.entry(package.name.clone()).or_default().push(package.version.clone());
    }
    for (name, versions) in &by_name {
        let mut distinct: Vec<String> = versions.clone();
        distinct.sort();
        distinct.dedup();
        if distinct.len() > 1 {
            report.duplicates.push((name.clone(), distinct));
        }
    }
    report.duplicates.sort();
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    for name in direct_names(&manifest) {
        if let Some(package) = report.packages.iter().find(|p| p.name == name) {
            report.direct.insert(name, package.version.clone());
        }
    }
    report.kit = kit_use(&manifest).or_else(|| kit_use(&lock));
    report
}

/// Общие прямые зависимости, разошедшиеся по версиям между программами:
/// имя → (проект, версия) по каждому. Порядок — по имени, внутри — по проекту.
pub fn diverged(reports: &[(String, &Report)]) -> Vec<(String, Vec<(String, String)>)> {
    let mut by_name: BTreeMap<String, BTreeMap<String, BTreeSet<String>>> = BTreeMap::new();
    for (project, report) in reports {
        for (name, version) in &report.direct {
            by_name.entry(name.clone()).or_default().entry(project.clone()).or_default().insert(version.clone());
        }
    }
    by_name
        .into_iter()
        .filter_map(|(name, uses)| {
            let versions: BTreeSet<&String> = uses.values().flat_map(|vs| vs.iter()).collect();
            if versions.len() < 2 {
                return None;
            }
            let list =
                uses.into_iter().flat_map(|(project, vs)| vs.into_iter().map(move |v| (project.clone(), v))).collect();
            Some((name, list))
        })
        .collect()
}

/// Краткий git-снимок папки проекта: ветка, число незакоммиченных строк,
/// последний тег и коммит. Без `.git` — `None`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GitSummary {
    /// Текущая ветка; `None` — отсоединённый HEAD.
    pub branch: Option<String>,
    /// Число строк `git status --porcelain` (изменений и новых файлов).
    pub changes: usize,
    /// Последний тег (`git describe --tags --abbrev=0`), если есть.
    pub last_tag: Option<String>,
    /// Короткий хэш последнего коммита.
    pub last_hash: String,
    /// Тема последнего коммита.
    pub last_subject: String,
    /// Время последнего коммита (Unix).
    pub last_time: i64,
}

/// Всё, что карточка проекта показывает о папке: cargo, git, зависимости и
/// заметки. Одно чтение с диска, без сети и без записей.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectData {
    /// `cargo metadata --locked --offline`: ошибка — текстом первой строки stderr.
    pub meta: Result<Meta, String>,
    /// Git-снимок, если папка под git.
    pub git: Option<GitSummary>,
    /// Почему git не прочитался, когда `.git` есть, а снимка нет.
    pub git_error: Option<String>,
    /// Офлайн-отчёт по lockfile; у не-Rust проектов — `None`.
    pub deps: Option<Report>,
    /// Заметки проекта из корня: имя файла → время правки (Unix).
    pub notes: Vec<(String, i64)>,
}

/// Файлы заметок, которые egui-карточка проекта ищет в корне папки.
pub const NOTE_FILES: [&str; 4] = ["HANDOFF.md", "TODO.md", "SPEC.md", "README.md"];

/// Прочитать данные проекта с диска одним проходом (для фонового чтения оболочки).
pub fn read_project(dir: &Path) -> ProjectData {
    let meta = crate::meta::meta_locked(dir);
    let (git, git_error) = git_summary(dir);
    let deps = dir.join("Cargo.toml").is_file().then(|| report(dir));
    let notes = NOTE_FILES
        .iter()
        .filter_map(|name| {
            let modified = std::fs::metadata(dir.join(name)).ok()?.modified().ok()?;
            let secs = modified.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
            Some((name.to_string(), secs))
        })
        .collect();
    ProjectData { meta, git, git_error, deps, notes }
}

/// Команда git без окна консоли и ожидания ввода (как `command` в `meta`).
fn git_command(dir: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir).stdin(Stdio::null());
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd.args(args);
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn git_summary(dir: &Path) -> (Option<GitSummary>, Option<String>) {
    if !dir.join(".git").exists() {
        return (None, None);
    }
    let Some(_) = git_command(dir, &["rev-parse", "--git-dir"]) else {
        return (None, Some("git rev-parse failed".to_owned()));
    };
    let branch = git_command(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).filter(|b| b != "HEAD");
    let changes =
        git_command(dir, &["status", "--porcelain"]).map_or(0, |s| s.lines().filter(|l| !l.is_empty()).count());
    let last_tag = git_command(dir, &["describe", "--tags", "--abbrev=0"]).filter(|t| !t.is_empty());
    let (last_hash, last_subject, last_time) = match git_command(dir, &["log", "-1", "--format=%h%x09%s%x09%ct"]) {
        Some(line) => {
            let mut fields = line.splitn(3, '\t');
            (
                fields.next().unwrap_or_default().to_owned(),
                fields.next().unwrap_or_default().to_owned(),
                fields.next().and_then(|t| t.parse().ok()).unwrap_or(0),
            )
        }
        None => (String::new(), String::new(), 0),
    };
    (Some(GitSummary { branch, changes, last_tag, last_hash, last_subject, last_time }), None)
}

// ─── Сетевая проверка: crates.io (dry-run) и RustSec ───────────────────────

/// Архив базы RustSec на GitHub — та же база, по которой проверяет `cargo audit`.
const ADVISORY_DB_URL: &str = "https://github.com/rustsec/advisory-db/archive/refs/heads/main.zip";
/// Архив базы моложе этого возраста не перекачивается.
const ADVISORY_DB_FRESH: Duration = Duration::from_secs(24 * 60 * 60);

/// Сетевой проверяльщик: seam между ядром и сетью. Ядро зовёт его только из
/// [`check_online`]; тесты подставляют фейк и сеть не трогают.
pub trait OnlineChecker {
    /// Вывод `cargo update --dry-run --verbose` в stderr (crates.io индекс).
    fn dry_run(&self, dir: &Path) -> Result<String, String>;
    /// Скачать архив базы RustSec. `Ok(None)` — база не менялась (304 по ETag);
    /// `Ok(Some((bytes, etag)))` — свежий архив и его ETag, если отдан.
    fn advisory_zip(&self, etag: Option<&str>) -> Result<Option<(Vec<u8>, Option<String>)>, String>;
}

/// Настоящий проверяльщик на reqwest (blocking): `cargo update --dry-run`
/// локальным cargo и загрузка архива базы RustSec с GitHub, как egui.
#[derive(Debug, Default, Clone, Copy)]
pub struct HttpChecker;

impl HttpChecker {
    /// Клиент reqwest с таймаутом и user-agent оболочки (как в egui).
    fn http(&self) -> Result<reqwest::blocking::Client, String> {
        reqwest::blocking::Client::builder()
            .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| e.to_string())
    }
}

impl OnlineChecker for HttpChecker {
    fn dry_run(&self, dir: &Path) -> Result<String, String> {
        let mut cmd = Command::new("cargo");
        cmd.current_dir(dir).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
        cmd.args(["update", "--dry-run", "--verbose"]).env("CARGO_TERM_COLOR", "never");
        anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
        let out = cmd.output().map_err(|e| format!("cargo: {e}"))?;
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        if out.status.success() {
            Ok(text)
        } else {
            let error = text.lines().find(|l| l.trim_start().starts_with("error")).unwrap_or("cargo update failed");
            Err(error.trim().to_owned())
        }
    }

    fn advisory_zip(&self, etag: Option<&str>) -> Result<Option<(Vec<u8>, Option<String>)>, String> {
        let http = self.http()?;
        let mut request = http.get(ADVISORY_DB_URL);
        if let Some(etag) = etag {
            request = request.header("If-None-Match", etag);
        }
        let response = request.send().map_err(|e| format!("RustSec: {}", e.without_url()))?;
        if response.status() == reqwest::StatusCode::NOT_MODIFIED {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(format!("RustSec: HTTP {}", response.status().as_u16()));
        }
        let etag = response.headers().get("etag").and_then(|v| v.to_str().ok()).map(str::to_owned);
        let bytes = response.bytes().map_err(|e| format!("RustSec: {}", e.without_url()))?.to_vec();
        Ok(Some((bytes, etag)))
    }
}

/// Разобрать вывод `cargo update --dry-run --verbose`: `Updating a v1 -> v2` —
/// совместимое обновление, `Unchanged a v1 (available: v2)` — осталось позади.
/// Прямые — первыми, внутри — по имени (как egui `parse_dry_run`).
pub fn parse_dry_run(text: &str, direct: &BTreeSet<String>) -> (Vec<Change>, Vec<Change>) {
    let (mut updates, mut held) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let mut words = line.split_whitespace();
        match words.next() {
            Some("Updating") | Some("Downgrading") => {
                let (Some(name), Some(from), Some("->"), Some(to)) =
                    (words.next(), words.next(), words.next(), words.next())
                else {
                    continue;
                };
                if !from.starts_with('v') {
                    continue; // «Updating crates.io index», «Updating git repository …»
                }
                updates.push(Change {
                    name: name.to_owned(),
                    from: from.trim_start_matches('v').to_owned(),
                    to: to.trim_start_matches('v').to_owned(),
                    direct: direct.contains(name),
                });
            }
            Some("Unchanged") => {
                let (Some(name), Some(from)) = (words.next(), words.next()) else { continue };
                let Some(to) = line.split(':').nth(1).map(|s| s.trim().trim_end_matches(')').trim_start_matches('v'))
                else {
                    continue;
                };
                held.push(Change {
                    name: name.to_owned(),
                    from: from.trim_start_matches('v').to_owned(),
                    to: to.to_owned(),
                    direct: direct.contains(name),
                });
            }
            _ => {}
        }
    }
    for list in [&mut updates, &mut held] {
        list.sort_by(|a, b| b.direct.cmp(&a.direct).then(a.name.cmp(&b.name)));
    }
    (updates, held)
}

/// Одна запись базы RustSec (markdown с ```toml-блоком впереди).
#[derive(Debug, Clone)]
struct AdvisoryEntry {
    id: String,
    package: String,
    title: String,
    url: Option<String>,
    informational: Option<String>,
    patched: Vec<String>,
    unaffected: Vec<String>,
}

impl AdvisoryEntry {
    /// Задевает ли запись эту версию: не исправлена и не из незатронутых.
    fn affects(&self, version: &semver::Version) -> bool {
        let matches = |reqs: &[String]| {
            reqs.iter().filter_map(|r| semver::VersionReq::parse(r).ok()).any(|req| req.matches(version))
        };
        !matches(&self.patched) && !matches(&self.unaffected)
    }
}

#[derive(Deserialize)]
struct AdvisoryFront {
    advisory: AdvisoryFields,
    #[serde(default)]
    versions: AdvisoryVersions,
}

#[derive(Deserialize)]
struct AdvisoryFields {
    id: String,
    package: String,
    url: Option<String>,
    informational: Option<String>,
    withdrawn: Option<String>,
}

#[derive(Deserialize, Default)]
struct AdvisoryVersions {
    #[serde(default)]
    patched: Vec<String>,
    #[serde(default)]
    unaffected: Vec<String>,
}

/// Запись базы из markdown-текста; снятые (`withdrawn`) записи пропускаются.
fn parse_advisory(text: &str) -> Option<AdvisoryEntry> {
    let text = text.replace("\r\n", "\n");
    let body = text.strip_prefix("```toml\n")?;
    let end = body.find("\n```")?;
    let front: AdvisoryFront = toml::from_str(&body[..end]).ok()?;
    if front.advisory.withdrawn.is_some() {
        return None;
    }
    let title =
        body[end + 4..].lines().find_map(|l| l.strip_prefix("# ")).map(|t| t.trim().to_owned()).unwrap_or_default();
    Some(AdvisoryEntry {
        id: front.advisory.id,
        package: front.advisory.package,
        title,
        url: front.advisory.url,
        informational: front.advisory.informational,
        patched: front.versions.patched,
        unaffected: front.versions.unaffected,
    })
}

/// Разобрать архив базы в карту пакет → записи. Пустой архив — ошибка:
/// молча пустая база выглядела бы как «уязвимостей нет».
fn parse_advisory_zip(bytes: &[u8]) -> Result<HashMap<String, Vec<AdvisoryEntry>>, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("RustSec: {e}"))?;
    let mut db: HashMap<String, Vec<AdvisoryEntry>> = HashMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(|e| format!("RustSec: {e}"))?;
        let name = file.name().to_owned();
        if !name.contains("/crates/") || !name.ends_with(".md") {
            continue;
        }
        let mut text = String::new();
        if file.read_to_string(&mut text).is_err() {
            continue;
        }
        if let Some(entry) = parse_advisory(&text) {
            db.entry(entry.package.clone()).or_default().push(entry);
        }
    }
    if db.is_empty() {
        return Err("RustSec: empty advisory database".into());
    }
    Ok(db)
}

/// Что из `Cargo.lock` задевают записи базы. Сверяются только пакеты с crates.io.
fn check_advisories(db: &HashMap<String, Vec<AdvisoryEntry>>, locked: &[LockedPackage]) -> Vec<AdvisoryHit> {
    let mut hits = Vec::new();
    for package in locked.iter().filter(|p| p.source.as_deref().is_some_and(|s| s.contains("crates.io"))) {
        let Some(entries) = db.get(&package.name) else { continue };
        let Ok(version) = semver::Version::parse(&package.version) else { continue };
        for entry in entries.iter().filter(|e| e.affects(&version)) {
            hits.push(AdvisoryHit {
                id: entry.id.clone(),
                package: package.name.clone(),
                version: package.version.clone(),
                title: entry.title.clone(),
                url: entry.url.clone().unwrap_or_else(|| format!("https://rustsec.org/advisories/{}.html", entry.id)),
                informational: entry.informational.clone(),
                patched: entry.patched.clone(),
            });
        }
    }
    hits.sort_by(|a, b| b.is_vulnerability().cmp(&a.is_vulnerability()).then(b.id.cmp(&a.id)));
    hits
}

/// Свежий ли кеш архива базы в `cache_dir` (моложе суток и читается).
fn advisory_zip_fresh(cache_dir: &Path) -> Option<Vec<u8>> {
    let zip = cache_dir.join("advisory-db.zip");
    let fresh = std::fs::metadata(&zip)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age < ADVISORY_DB_FRESH);
    fresh.then(|| std::fs::read(&zip).ok()).flatten()
}

/// Явная сетевая проверка проекта: офлайн-отчёт плюс совместимые обновления
/// с crates.io (`cargo update --dry-run`) и сверка с базой RustSec.
/// Зовётся только по явному запросу рабочего профиля оболочки;
/// весь сетевой доступ — через переданный [`OnlineChecker`], база кешется
/// архивом в `cache_dir` (рядом с настройками, как у egui) на сутки с ETag.
pub fn check_online(dir: &Path, cache_dir: &Path, checker: &dyn OnlineChecker) -> Report {
    let mut report = report(dir);
    report.online_checked = true;
    let direct: BTreeSet<String> = report.direct.keys().cloned().collect();
    match checker.dry_run(dir) {
        Ok(text) => {
            let (updates, held) = parse_dry_run(&text, &direct);
            report.updates = updates;
            report.held = held;
        }
        Err(e) => report.error = Some(e),
    }

    let zip_path = cache_dir.join("advisory-db.zip");
    let etag_path = cache_dir.join("advisory-db.etag");
    let mut archive = advisory_zip_fresh(cache_dir);
    if archive.is_none() {
        let etag = std::fs::read_to_string(&etag_path).ok();
        match checker.advisory_zip(etag.as_deref().map(str::trim)) {
            Ok(Some((bytes, new_etag))) => {
                // Сначала убедиться, что архив разбирается, только потом кешировать.
                match parse_advisory_zip(&bytes) {
                    Ok(_) => {
                        let _ = std::fs::create_dir_all(cache_dir);
                        let tmp = zip_path.with_extension("zip.tmp");
                        if std::fs::write(&tmp, &bytes).is_ok() {
                            let _ = std::fs::rename(&tmp, &zip_path);
                        }
                        if let Some(new_etag) = &new_etag {
                            let _ = std::fs::write(&etag_path, new_etag);
                        }
                        archive = Some(bytes);
                    }
                    Err(e) => report.rustsec_error = Some(e),
                }
            }
            Ok(None) => {
                // Не менялась — сдвинуть время файла и взять кеш.
                if let Ok(file) = std::fs::File::options().write(true).open(&zip_path) {
                    let _ = file.set_modified(std::time::SystemTime::now());
                }
                archive = std::fs::read(&zip_path).ok();
            }
            Err(e) => {
                // Сеть недоступна: сверяемся по прежнему кешу, если он есть.
                report.rustsec_error = Some(e);
                archive = std::fs::read(&zip_path).ok();
            }
        }
    }
    match archive {
        Some(bytes) => match parse_advisory_zip(&bytes) {
            Ok(db) => report.advisories = check_advisories(&db, &report.packages),
            Err(e) => {
                if report.rustsec_error.is_none() {
                    report.rustsec_error = Some(e);
                }
            }
        },
        None => {
            if report.rustsec_error.is_none() {
                report.rustsec_error = Some("RustSec: advisory database not downloaded".into());
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCK: &str = "\
# This file is automatically @generated by Cargo.\n\
version = 3\n\
\n\
[[package]]\n\
name = \"demoapp\"\n\
version = \"0.2.0\"\n\
\n\
[[package]]\n\
name = \"serde\"\n\
version = \"1.0.210\"\n\
source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
\n\
[[package]]\n\
name = \"serde\"\n\
version = \"1.0.219\"\n\
source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
\n\
[[package]]\n\
name = \"anvil-ui\"\n\
version = \"0.1.0\"\n\
source = \"git+https://github.com/AgitAngst/Anvil?tag=kit-v0.3.0#0123456789abcdef0123456789abcdef01234567\"\n\
";

    const MANIFEST: &str = "\
[package]\n\
name = \"demoapp\"\n\
version = \"0.2.0\"\n\
\n\
[dependencies]\n\
serde = \"1\"\n\
anvil-ui = { git = \"https://github.com/AgitAngst/Anvil\", tag = \"kit-v0.3.0\" }\n\
\n\
[dev-dependencies]\n\
anyhow = \"1\"\n\
\n\
[target.'cfg(windows)'.dependencies]\n\
winapi = \"0.3\"\n\
\n\
[workspace.dependencies]\n\
tokio = { version = \"1\", features = [\"rt\"] }\n\
";

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anvil-deps-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir.join("Cargo.toml"), MANIFEST);
        write(&dir.join("Cargo.lock"), LOCK);
        write(&dir.join("src/main.rs"), "fn main() {}\n");
        write(&dir.join("HANDOFF.md"), "# Demo\n");
        dir
    }

    #[test]
    fn parse_lock_reads_packages_and_sources() {
        let packages = parse_lock(LOCK);
        assert_eq!(packages.len(), 4);
        assert_eq!(packages[1].name, "serde");
        assert_eq!(packages[1].version, "1.0.210");
        assert_eq!(packages[0].source, None);
        assert!(packages[3].source.as_deref().is_some_and(|s| s.contains("kit-v0.3.0")));
        assert!(parse_lock("not toml [[[").is_empty());
    }

    #[test]
    fn direct_names_covers_all_dependency_tables() {
        let names = direct_names(MANIFEST);
        let got: Vec<&str> = names.iter().map(String::as_str).collect();
        assert_eq!(got, ["anvil-ui", "anyhow", "serde", "tokio", "winapi"]);
    }

    #[test]
    fn compatible_matches_cargo_caret_rules() {
        assert!(compatible("1.2.3", "1.9.0"));
        assert!(!compatible("1.2.3", "2.0.0"));
        assert!(compatible("0.2.3", "0.2.9"));
        assert!(!compatible("0.2.3", "0.3.0"));
        assert!(compatible("0.0.3", "0.0.3"));
        assert!(!compatible("0.0.3", "0.0.4"));
        assert!(!compatible("garbage", "1.0.0"));
    }

    #[test]
    fn kit_use_reads_tag_and_commit_from_git_source() {
        let text = "anvil-ui = { git = \"https://github.com/AgitAngst/Anvil\", tag = \"kit-v0.3.0\" }\n\
            source = \"git+https://github.com/AgitAngst/Anvil?tag=kit-v0.3.0#0123456789abcdef0123456789abcdef01234567\"";
        let kit = kit_use(text).unwrap();
        assert_eq!(kit.tag.as_deref(), Some("kit-v0.3.0"));
        assert_eq!(kit.commit, "0123456789abcdef0123456789abcdef01234567");
        assert!(kit_use("[dependencies]\nserde = \"1\"\n").is_none());
        let table = kit_use(MANIFEST).unwrap();
        assert_eq!(table.tag.as_deref(), Some("kit-v0.3.0"));
        assert!(table.commit.is_empty(), "в табличной форме коммита нет");
    }

    #[test]
    fn report_and_attention_from_disk_fixture() {
        let dir = fixture("report");
        let report = report(&dir);
        assert!(report.error.is_none(), "{:?}", report.error);
        assert_eq!(report.total(), 4);
        assert_eq!(report.direct.get("serde").map(String::as_str), Some("1.0.210"));
        assert_eq!(report.direct.get("anvil-ui").map(String::as_str), Some("0.1.0"));
        assert!(!report.direct.contains_key("anyhow"), "нет в lockfile — не выдумываем");
        assert_eq!(report.duplicates, [("serde".to_owned(), vec!["1.0.210".to_owned(), "1.0.219".to_owned()])]);
        assert_eq!(attention(&report), 1);
        assert_eq!(report.kit.as_ref().and_then(|k| k.tag.as_deref()), Some("kit-v0.3.0"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn report_without_lockfile_is_honest_error() {
        let dir = std::env::temp_dir().join(format!("anvil-deps-nolock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let report = report(&dir);
        assert!(report.error.as_deref().is_some_and(|e| e.contains("Cargo.lock")), "{:?}", report.error);
        assert!(report.packages.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn diverged_finds_shared_direct_dep_at_two_versions() {
        let a = Report {
            direct: BTreeMap::from([("serde".into(), "1.0.210".into()), ("tokio".into(), "1.40.0".into())]),
            ..Report::default()
        };
        let b = Report {
            direct: BTreeMap::from([("serde".into(), "1.0.219".into()), ("tokio".into(), "1.40.0".into())]),
            ..Report::default()
        };
        let list = diverged(&[("alpha".to_owned(), &a), ("beta".to_owned(), &b)]);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].0, "serde");
        assert_eq!(list[0].1, [("alpha".to_owned(), "1.0.210".to_owned()), ("beta".to_owned(), "1.0.219".to_owned())]);
    }

    #[test]
    fn read_project_on_fixture_without_git() {
        let dir = fixture("project");
        let data = read_project(&dir);
        // cargo metadata на фикстуре: пакет без зависимостей из сети — ок или честная ошибка среды.
        if let Ok(meta) = &data.meta {
            assert_eq!(meta.version.as_deref(), Some("0.2.0"));
            assert_eq!(meta.bins.len(), 1);
        }
        assert!(data.git.is_none() && data.git_error.is_none(), "без .git снимка нет и ошибки нет");
        let deps = data.deps.expect("Cargo.toml есть — отчёт собран");
        assert_eq!(deps.total(), 4);
        assert_eq!(data.notes.len(), 1);
        assert_eq!(data.notes[0].0, "HANDOFF.md");
        std::fs::remove_dir_all(&dir).ok();
    }

    // ── Сетевая проверка: подмена сети фейком, ни одного настоящего запроса ──

    const ADVISORY: &str = "```toml\n[advisory]\nid = \"RUSTSEC-2020-0105\"\npackage = \"abi_stable\"\ndate = \"2020-12-21\"\n\
        url = \"https://example.org/44\"\n\n[versions]\npatched = [\">= 0.9.1\"]\nunaffected = [\"< 0.4.0\"]\n```\n\n\
        # Update unsound DrainFilter\n\nText.\n";

    const ONLINE_LOCK: &str = "\
version = 3\n\
\n\
[[package]]\n\
name = \"demoapp\"\n\
version = \"0.2.0\"\n\
\n\
[[package]]\n\
name = \"serde\"\n\
version = \"1.0.210\"\n\
source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
\n\
[[package]]\n\
name = \"abi_stable\"\n\
version = \"0.8.0\"\n\
source = \"registry+https://github.com/rust-lang/crates.io-index\"\n\
";

    const ONLINE_MANIFEST: &str = "\
[package]\n\
name = \"demoapp\"\n\
version = \"0.2.0\"\n\
\n\
[dependencies]\n\
serde = \"1\"\n\
";

    const DRY_RUN: &str = "    Updating crates.io index\n    Updating serde v1.0.210 -> v1.0.219\n    Updating cfg-if v1.0.0 -> v1.0.1\n    Unchanged tokio v1.40.0 (available: v1.41.0)\n    Unchanged serde v1.0.210 (latest: v2.0.0)\n";

    /// CRC-32 (IEEE) для ручной сборки Stored-zip в тестах.
    fn crc32(data: &[u8]) -> u32 {
        let mut table = [0u32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let mut crc = i as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { 0xEDB8_8320 ^ (crc >> 1) } else { crc >> 1 };
            }
            *slot = crc;
        }
        let mut crc = 0xFFFF_FFFFu32;
        for byte in data {
            crc = table[((crc ^ u32::from(*byte)) & 0xFF) as usize] ^ (crc >> 8);
        }
        crc ^ 0xFFFF_FFFF
    }

    /// Архив базы в памяти (Stored, без сжатия): одна запись про abi_stable.
    /// Собирается вручную, чтобы тесту писателя `zip` не требовалось.
    fn advisory_zip_bytes() -> Vec<u8> {
        let name = b"advisory-db-main/crates/abi_stable/RUSTSEC-2020-0105.md";
        let data = ADVISORY.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;
        let mut out = Vec::new();
        // Локальный заголовок файла.
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes()); // версия
        out.extend_from_slice(&0u16.to_le_bytes()); // флаги
        out.extend_from_slice(&0u16.to_le_bytes()); // метод: Stored
        out.extend_from_slice(&0u16.to_le_bytes()); // время
        out.extend_from_slice(&0u16.to_le_bytes()); // дата
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // доп. поля
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        let cd_offset = out.len() as u32;
        // Центральный каталог.
        out.extend_from_slice(b"PK\x01\x02");
        out.extend_from_slice(&20u16.to_le_bytes()); // версия создателя
        out.extend_from_slice(&20u16.to_le_bytes()); // версия распаковки
        out.extend_from_slice(&0u16.to_le_bytes()); // флаги
        out.extend_from_slice(&0u16.to_le_bytes()); // метод
        out.extend_from_slice(&0u16.to_le_bytes()); // время
        out.extend_from_slice(&0u16.to_le_bytes()); // дата
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // доп. поля
        out.extend_from_slice(&0u16.to_le_bytes()); // комментарий
        out.extend_from_slice(&0u16.to_le_bytes()); // диск
        out.extend_from_slice(&0u16.to_le_bytes()); // внеш. атрибуты внутр.
        out.extend_from_slice(&0u32.to_le_bytes()); // внеш. атрибуты
        out.extend_from_slice(&0u32.to_le_bytes()); // смещение локального заголовка
        out.extend_from_slice(name);
        let cd_size = out.len() as u32 - cd_offset;
        // Конец архива.
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes()); // диск
        out.extend_from_slice(&0u16.to_le_bytes()); // диск каталога
        out.extend_from_slice(&1u16.to_le_bytes()); // записей на диске
        out.extend_from_slice(&1u16.to_le_bytes()); // всего записей
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // комментарий
        out
    }

    /// Тестовая подмена сети: canned dry-run и архив, счётчики вызовов.
    struct FakeChecker {
        dry: Result<String, String>,
        zip: Result<Option<(Vec<u8>, Option<String>)>, String>,
        dry_calls: std::cell::Cell<usize>,
        zip_calls: std::cell::Cell<usize>,
    }

    impl FakeChecker {
        fn new(dry: Result<String, String>, zip: Result<Option<(Vec<u8>, Option<String>)>, String>) -> Self {
            FakeChecker { dry, zip, dry_calls: std::cell::Cell::new(0), zip_calls: std::cell::Cell::new(0) }
        }
    }

    impl OnlineChecker for FakeChecker {
        fn dry_run(&self, _dir: &Path) -> Result<String, String> {
            self.dry_calls.set(self.dry_calls.get() + 1);
            self.dry.clone()
        }

        fn advisory_zip(&self, _etag: Option<&str>) -> Result<Option<(Vec<u8>, Option<String>)>, String> {
            self.zip_calls.set(self.zip_calls.get() + 1);
            self.zip.clone()
        }
    }

    fn online_fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anvil-deps-online-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        write(&dir.join("Cargo.toml"), ONLINE_MANIFEST);
        write(&dir.join("Cargo.lock"), ONLINE_LOCK);
        dir
    }

    fn cache_fixture(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("anvil-deps-cache-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_dry_run_sorts_direct_first_and_skips_index_lines() {
        let direct: BTreeSet<String> = ["serde".to_owned()].into_iter().collect();
        let (updates, held) = parse_dry_run(DRY_RUN, &direct);
        assert_eq!(updates.len(), 2);
        assert_eq!(updates[0].name, "serde");
        assert!(updates[0].direct && updates[0].compatible());
        assert_eq!(updates[1].name, "cfg-if");
        assert!(!updates[1].direct);
        assert_eq!(held.len(), 2);
        assert_eq!(held[0].name, "serde", "прямая удержанная — первой");
        assert!(!held[0].compatible(), "1.0.210 → 2.0.0 несовместимо");
        assert_eq!(held[1].name, "tokio");
    }

    #[test]
    fn check_online_merges_dry_run_advisories_and_caches_zip() {
        let dir = online_fixture("merge");
        let cache = cache_fixture("merge");
        let fake =
            FakeChecker::new(Ok(DRY_RUN.to_owned()), Ok(Some((advisory_zip_bytes(), Some("\"etag1\"".to_owned())))));
        let report = check_online(&dir, &cache, &fake);
        assert!(report.online_checked);
        assert!(report.error.is_none(), "{:?}", report.error);
        assert!(report.rustsec_error.is_none(), "{:?}", report.rustsec_error);
        assert_eq!(report.updates.len(), 2);
        assert_eq!(report.advisories.len(), 1);
        assert_eq!(report.advisories[0].id, "RUSTSEC-2020-0105");
        assert_eq!(report.advisories[0].package, "abi_stable");
        assert_eq!(report.advisories[0].version, "0.8.0");
        assert!(report.advisories[0].is_vulnerability());
        assert_eq!(report.vulnerabilities(), 1);
        // attention: 1 совпадение + 1 прямая совместимая + 1 мажорная прямая.
        assert_eq!(attention(&report), 3);
        // Архив и ETag закэшированы для следующих визитов.
        assert!(cache.join("advisory-db.zip").exists());
        assert_eq!(std::fs::read_to_string(cache.join("advisory-db.etag")).unwrap(), "\"etag1\"");
        assert_eq!(fake.dry_calls.get(), 1);
        assert_eq!(fake.zip_calls.get(), 1);
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&cache).ok();
    }

    #[test]
    fn check_online_fresh_cache_skips_network_and_304_uses_cache() {
        let dir = online_fixture("cache");
        let cache = cache_fixture("cache");
        // Свежий кеш: сеть за базой не зовётся вовсе.
        std::fs::write(cache.join("advisory-db.zip"), advisory_zip_bytes()).unwrap();
        let fake = FakeChecker::new(Ok(DRY_RUN.to_owned()), Err("сеть не должна зваться".into()));
        let report = check_online(&dir, &cache, &fake);
        assert_eq!(fake.zip_calls.get(), 0, "свежий архив — без сети");
        assert_eq!(report.advisories.len(), 1);
        // Протухший кеш + 304: сверка по кешу, ошибка не ставится.
        let old = std::time::SystemTime::now() - Duration::from_secs(2 * 24 * 60 * 60);
        std::fs::File::options().write(true).open(cache.join("advisory-db.zip")).unwrap().set_modified(old).unwrap();
        let fake = FakeChecker::new(Ok(DRY_RUN.to_owned()), Ok(None));
        let report = check_online(&dir, &cache, &fake);
        assert_eq!(fake.zip_calls.get(), 1);
        assert!(report.rustsec_error.is_none(), "{:?}", report.rustsec_error);
        assert_eq!(report.advisories.len(), 1, "304 — прежний архив в деле");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&cache).ok();
    }

    #[test]
    fn check_online_errors_are_honest_and_do_not_block_each_other() {
        let dir = online_fixture("errors");
        let cache = cache_fixture("errors");
        let fake = FakeChecker::new(Err("cargo: no network".to_owned()), Ok(Some((advisory_zip_bytes(), None))));
        let report = check_online(&dir, &cache, &fake);
        assert_eq!(report.error.as_deref(), Some("cargo: no network"));
        assert!(report.updates.is_empty() && report.held.is_empty());
        assert_eq!(report.advisories.len(), 1, "RustSec сверен несмотря на сбой crates.io");
        // База недоступна и кеша нет: совпадения пусты, ошибка видна честно.
        let dir2 = online_fixture("errors2");
        let cache2 = cache_fixture("errors2");
        let fake = FakeChecker::new(Ok(DRY_RUN.to_owned()), Err("RustSec: dns".to_owned()));
        let report = check_online(&dir2, &cache2, &fake);
        assert_eq!(report.rustsec_error.as_deref(), Some("RustSec: dns"));
        assert!(report.advisories.is_empty());
        assert_eq!(report.updates.len(), 2, "dry-run в деле несмотря на сбой базы");
        std::fs::remove_dir_all(&dir).ok();
        std::fs::remove_dir_all(&cache).ok();
        std::fs::remove_dir_all(&dir2).ok();
        std::fs::remove_dir_all(&cache2).ok();
    }

    #[test]
    fn advisory_entry_parsing_and_version_matching() {
        let entry = parse_advisory(ADVISORY).unwrap();
        let v = |s: &str| semver::Version::parse(s).unwrap();
        assert!(entry.affects(&v("0.8.0")));
        assert!(!entry.affects(&v("0.9.1")), "исправленная");
        assert!(!entry.affects(&v("0.3.9")), "незатронутая");
        let withdrawn = ADVISORY.replace("date = ", "withdrawn = \"2021-01-01\"\ndate = ");
        assert!(parse_advisory(&withdrawn).is_none());
        let db = parse_advisory_zip(&advisory_zip_bytes()).unwrap();
        let locked = [
            LockedPackage {
                name: "abi_stable".into(),
                version: "0.8.0".into(),
                source: Some("registry+https://github.com/rust-lang/crates.io-index".into()),
            },
            LockedPackage { name: "abi_stable".into(), version: "0.8.0".into(), source: None },
            LockedPackage {
                name: "abi_stable".into(),
                version: "0.9.2".into(),
                source: Some("registry+https://github.com/rust-lang/crates.io-index".into()),
            },
        ];
        let hits = check_advisories(&db, &locked);
        assert_eq!(hits.len(), 1, "только crates.io-версия из затронутого диапазона");
        assert_eq!(hits[0].patched, [">= 0.9.1"]);
    }
}
