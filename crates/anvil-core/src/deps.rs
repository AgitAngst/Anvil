//! Зависимости и данные проекта для Кузницы без сети: отчёт по `Cargo.lock`
//! и корневому `Cargo.toml` (прямые зависимости, дубли версий, набор Anvil),
//! а также одно чтение проекта для карточки (`cargo metadata --locked
//! --offline`, краткий git-снимок, заметки HANDOFF/TODO/SPEC/README).
//! Ничего не пишется, сеть не используется: доступность обновлений на
//! crates.io и сверка с RustSec остаются работой egui-оболочки (`crates/anvil`).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};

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

/// Офлайн-отчёт по зависимостям одного проекта.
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
    /// Почему отчёт не собран (нет/не читается lockfile).
    pub error: Option<String>,
}

impl Report {
    /// Сколько всего пакетов в lockfile.
    pub fn total(&self) -> usize {
        self.packages.len()
    }
}

/// Сколько внимания у проекта в офлайн-отчёте: имена с несколькими версиями
/// в lockfile. Уязвимости и обновления офлайн не видны и не выдумываются.
pub fn attention(report: &Report) -> usize {
    report.duplicates.len()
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
}
