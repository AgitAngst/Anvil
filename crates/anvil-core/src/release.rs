//! Выпуск версии (общее ядро обеих оболочек): какой будет версия, что поменять
//! в `Cargo.toml`, черновик заметок, есть ли workflow выпуска и тег, состояние
//! git-репозитория, сценарий выпуска шагами ([`Step`]) и его исполнение
//! ([`run_steps`] — исполнитель передаётся вызывающим, поэтому тесты гоняют
//! сценарий на подмене без реальных команд) и упаковка архивов по соглашению
//! (`docs/RELEASES.md`). Сама публикация в GitHub Release остаётся в
//! egui-приложении (`crates/anvil/src/release.rs`): нужен токен и сеть.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub use anvil_update::Version;
use toml_edit::{DocumentMut, Item, Value};

/// Команда без мелькающего окна консоли и без ожидания ввода (как `run` в egui-крейте).
fn command(program: &str, dir: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(dir).stdin(Stdio::null());
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    cmd
}

/// Запустить и вернуть stdout. Ненулевой код выхода — ошибка с текстом stderr.
fn output(program: &str, dir: &Path, args: &[&str]) -> Result<String, String> {
    let out = command(program, dir).args(args).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.lines().find(|l| !l.trim().is_empty()).unwrap_or("error").trim().to_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bump {
    Patch,
    Minor,
    Major,
}

/// Следующая версия: без хвоста пред-выпуска, с нужным разрядом.
pub fn bump(base: &Version, how: Bump) -> Version {
    let (major, minor, patch) = match how {
        Bump::Patch if base.pre.is_some() => (base.major, base.minor, base.patch),
        Bump::Patch => (base.major, base.minor, base.patch + 1),
        Bump::Minor => (base.major, base.minor + 1, 0),
        Bump::Major => (base.major + 1, 0, 0),
    };
    Version { major, minor, patch, pre: None }
}

/// От чего считать: большая из версии в `Cargo.toml` и последнего тега — они бывают разошедшимися.
pub fn base(cargo: Option<&str>, last_tag: Option<&str>) -> Version {
    let parse = |v: Option<&str>| v.and_then(Version::parse);
    match (parse(cargo), parse(last_tag)) {
        (Some(a), Some(b)) => a.max(b),
        (Some(v), None) | (None, Some(v)) => v,
        (None, None) => Version { major: 0, minor: 1, patch: 0, pre: None },
    }
}

/// Правка одного файла: что было, что станет, и как это сказать человеку.
#[derive(Debug, Clone, PartialEq)]
pub struct FileEdit {
    pub path: PathBuf,
    pub text: String,
    /// Что меняется: `workspace.package.version`, `dependencies.anvil-ui`…
    pub what: Vec<String>,
}

/// Что поменять в манифестах проекта, чтобы версия стала `new`: версии пакетов (и общая версия
/// workspace), а также `version` у path-зависимостей между своими крейтами — иначе после
/// `0.1 → 0.2` cargo их не соберёт.
pub fn plan_edits(dir: &Path, old: &str, new: &str) -> Result<Vec<FileEdit>, String> {
    let mut manifests = member_manifests(dir)?;
    let root = dir.join("Cargo.toml");
    if !manifests.iter().any(|m| crate::meta::same_dir(m, &root)) {
        manifests.insert(0, root);
    }
    let mut edits = Vec::new();
    for path in manifests {
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if let Some((text, what)) = edit_manifest(&text, old, new)? {
            edits.push(FileEdit { path, text, what });
        }
    }
    Ok(edits)
}

fn member_manifests(dir: &Path) -> Result<Vec<PathBuf>, String> {
    #[derive(serde::Deserialize)]
    struct Metadata {
        packages: Vec<Package>,
    }
    #[derive(serde::Deserialize)]
    struct Package {
        manifest_path: PathBuf,
    }
    let json = output("cargo", dir, &["metadata", "--no-deps", "--offline", "--format-version", "1"])?;
    let meta: Metadata = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(meta.packages.into_iter().map(|p| p.manifest_path).collect())
}

/// Поменять версию в одном манифесте. `None` — менять нечего.
fn edit_manifest(text: &str, old: &str, new: &str) -> Result<Option<(String, Vec<String>)>, String> {
    let mut doc: DocumentMut = text.parse().map_err(|e: toml_edit::TomlError| e.to_string())?;
    let mut what = Vec::new();

    for (section, label) in [("package", "package.version"), ("workspace", "workspace.package.version")] {
        let item = match section {
            "package" => doc.get_mut("package").and_then(|p| p.get_mut("version")),
            _ => doc.get_mut("workspace").and_then(|w| w.get_mut("package")).and_then(|p| p.get_mut("version")),
        };
        if let Some(item) = item
            && set_if(item, old, new)
        {
            what.push(label.to_owned());
        }
    }

    // Зависимости: [dependencies], [dev-…], [build-…], [workspace.dependencies], [target.*.…].
    let mut tables: Vec<Vec<String>> = Vec::new();
    for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
        tables.push(vec![kind.into()]);
        tables.push(vec!["workspace".into(), kind.into()]);
    }
    if let Some(targets) = doc.get("target").and_then(Item::as_table_like) {
        for (target, _) in targets.iter() {
            for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
                tables.push(vec!["target".into(), target.to_owned(), kind.into()]);
            }
        }
    }
    for path in tables {
        let mut item = Some(doc.as_item_mut());
        for key in &path {
            item = item.and_then(|i| i.get_mut(key.as_str()));
        }
        let Some(table) = item.and_then(Item::as_table_like_mut) else { continue };
        for (name, dep) in table.iter_mut() {
            let Some(dep) = dep.as_table_like_mut() else { continue };
            if dep.get("path").is_none() {
                continue;
            }
            if let Some(version) = dep.get_mut("version")
                && set_if(version, old, new)
            {
                what.push(format!("{}.{}", path.join("."), name.get()));
            }
        }
    }
    Ok((!what.is_empty()).then(|| (doc.to_string(), what)))
}

/// Если значение — строка `old` (или `=old`, `^old`), заменить на `new`, сохранив оформление.
fn set_if(item: &mut Item, old: &str, new: &str) -> bool {
    let Some(value) = item.as_value_mut() else { return false };
    let Some(current) = value.as_str() else { return false };
    let prefix = current.strip_suffix(old).filter(|p| p.is_empty() || *p == "=" || *p == "^");
    let Some(prefix) = prefix else { return false };
    let decor = value.decor().clone();
    *value = Value::from(format!("{prefix}{new}"));
    *value.decor_mut() = decor;
    true
}

/// Черновик заметок: заголовок и список коммитов после прошлого тега (без служебных «Release …»).
pub fn draft_notes(dir: &Path, last_tag: Option<&str>, version: &Version) -> String {
    let range = last_tag.map(|t| format!("{t}..HEAD"));
    let mut args = vec!["log", "--no-merges", "--format=%s"];
    if let Some(range) = &range {
        args.push(range);
    }
    let subjects = output("git", dir, &args).unwrap_or_default();
    let mut notes = format!("## v{version}\n\n");
    for subject in subjects.lines().filter(|s| !s.trim().is_empty() && !s.starts_with("Release v")) {
        notes.push_str(&format!("- {}\n", subject.trim()));
    }
    notes
}

/// Есть ли в проекте workflow, который собирает выпуск по тегу (тогда выпуск делает CI).
pub fn has_release_workflow(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir.join(".github").join("workflows")) else { return false };
    entries.flatten().any(|e| {
        let text = std::fs::read_to_string(e.path()).unwrap_or_default();
        text.contains("tags:") && (text.contains("rust-release.yml") || text.contains("gh release create"))
    })
}

/// Последний тег (похожего на версию может не быть — тогда `None`).
pub fn last_tag(dir: &Path) -> Option<String> {
    let tag = output("git", dir, &["describe", "--tags", "--abbrev=0"]).ok()?;
    let tag = tag.trim();
    (!tag.is_empty()).then(|| tag.to_owned())
}

pub fn tag_exists(dir: &Path, tag: &str) -> bool {
    output("git", dir, &["rev-parse", "-q", "--verify", &format!("refs/tags/{tag}")]).is_ok()
}

/// Упаковать по соглашению: `<bin>-X.Y.Z-windows-x64.zip` на каждый бинарник и общий `SHA256SUMS`.
pub fn package(exes: &[(String, PathBuf)], version: &Version, out: &Path) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    let mut sums = String::new();
    for (bin, exe) in exes {
        let name = anvil_update::asset_name(bin, version);
        let path = out.join(&name);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).map_err(|e| e.to_string())?);
        let file_name = exe.file_name().ok_or("no exe name")?.to_string_lossy().into_owned();
        zip.start_file(file_name, zip::write::SimpleFileOptions::default()).map_err(|e| e.to_string())?;
        let data = std::fs::read(exe).map_err(|e| format!("{}: {e}", exe.display()))?;
        zip.write_all(&data).map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?;
        sums.push_str(&format!("{}  {name}\n", anvil_update::install::sha256(&path)?));
        files.push(path);
    }
    let sums_path = out.join("SHA256SUMS");
    std::fs::write(&sums_path, sums).map_err(|e| e.to_string())?;
    files.push(sums_path);
    Ok(files)
}

/// Файлы упаковки из папки выпуска: архивы `.zip` и `SHA256SUMS` по возрастанию имени.
pub fn packaged_files(out: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(out) else { return Vec::new() };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "zip") || p.file_name().is_some_and(|n| n == "SHA256SUMS"))
        .collect();
    files.sort();
    files
}

/// Создать GitHub Release и залить файлы по токену вызывающего (оболочка сама
/// находит токен — `find_token` ядра; секрет в журнал не попадает).
/// Возвращает адрес страницы выпуска.
pub fn publish_with_token(
    token: &str,
    repo: &str,
    tag: &str,
    notes: &str,
    prerelease: bool,
    files: &[PathBuf],
) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Created {
        html_url: String,
        upload_url: String,
    }
    let http = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(300))
        .build()
        .map_err(|e| e.to_string())?;
    let body = serde_json::json!({
        "tag_name": tag, "name": tag, "body": notes, "prerelease": prerelease, "draft": false,
    });
    let response = http
        .post(format!("https://api.github.com/repos/{repo}/releases"))
        .bearer_auth(token)
        .header("Accept", "application/vnd.github+json")
        .json(&body)
        .send()
        .map_err(|e| e.without_url().to_string())?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        return Err(format!("create release: HTTP {status}"));
    }
    let created: Created = response.json().map_err(|e| e.without_url().to_string())?;
    // `upload_url` — шаблон `…/assets{?name,label}`.
    let upload = created.upload_url.split('{').next().unwrap_or(&created.upload_url).to_owned();
    if !upload.starts_with("https://uploads.github.com/repos/") {
        return Err("unexpected release upload host".into());
    }
    for file in files {
        let name = file.file_name().ok_or("no file name")?.to_string_lossy().into_owned();
        let kind = if name.ends_with(".zip") { "application/zip" } else { "text/plain" };
        let data = std::fs::read(file).map_err(|e| e.to_string())?;
        let mut url = reqwest::Url::parse(&upload).map_err(|_| "invalid release upload URL")?;
        url.query_pairs_mut().append_pair("name", &name);
        let response = http
            .post(url)
            .bearer_auth(token)
            .header("Content-Type", kind)
            .body(data)
            .send()
            .map_err(|e| e.without_url().to_string())?;
        if !response.status().is_success() {
            return Err(format!("upload {name}: HTTP {}", response.status().as_u16()));
        }
    }
    Ok(created.html_url)
}

/// Хеш текста файла для снимка плана (исполнение сверяет, что файлы не изменились).
pub fn hash_text(text: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// Один файл снимка плана: путь, хеш содержимого на момент плана и запланированный текст.
#[derive(Debug, Clone, PartialEq)]
pub struct FileSnapshot {
    pub path: PathBuf,
    pub before_hash: String,
    pub planned: String,
}

/// Снимок плана: хеши текущих файлов для каждой запланированной правки.
/// Чтение файлов — вызывающий (в тестах — подмена).
pub fn snapshot_plan(edits: &[FileEdit], read: &dyn Fn(&Path) -> Option<String>) -> Vec<FileSnapshot> {
    edits
        .iter()
        .map(|e| FileSnapshot {
            path: e.path.clone(),
            before_hash: read(&e.path).map(|t| hash_text(&t)).unwrap_or_default(),
            planned: e.text.clone(),
        })
        .collect()
}

/// План устарел: файл исчез или его содержимое изменилось с момента плана —
/// перед любыми правками выпуск надо перепланировать, а не писать поверх.
pub fn plan_is_stale(snapshot: &[FileSnapshot], read: &dyn Fn(&Path) -> Option<String>) -> bool {
    snapshot.iter().any(|s| match read(&s.path) {
        Some(text) => hash_text(&text) != s.before_hash,
        None => true,
    })
}

/// Как выпуск попадёт вовне: собирает CI по тегу, сам Anvil или только локально.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Ci,
    Upload,
    Local,
}

/// Режим по признакам проекта: workflow выпуска и GitHub вне проекта не видны
/// адресу `origin`, его даёт вызывающий (в egui — токен и разбор URL).
pub fn mode_of(github: bool, has_workflow: bool) -> Mode {
    match (github, has_workflow) {
        (true, true) => Mode::Ci,
        (true, false) => Mode::Upload,
        (false, _) => Mode::Local,
    }
}

/// `owner/name` из адреса GitHub (`https://…`, `git@github.com:…`, `ssh://…`), иначе `None`.
pub fn github_repo(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))?;
    let rest = rest.trim_end_matches('/').strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let owner = parts.next()?;
    let name = parts.next()?;
    (!owner.is_empty() && !name.is_empty() && parts.next().is_none()).then(|| format!("{owner}/{name}"))
}

/// Состояние git-репозитория для проверок мастера (только чтение).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitState {
    pub head: String,
    pub changes: usize,
    pub branch: Option<String>,
    pub upstream: bool,
    pub ahead: u32,
    pub behind: u32,
    pub remote_url: Option<String>,
}

/// Снимок репозитория одним `git status --porcelain --branch` и адресом origin.
pub fn git_state(dir: &Path) -> Option<GitState> {
    let status = output("git", dir, &["status", "--porcelain", "--branch"]).ok()?;
    let mut state = GitState {
        head: output("git", dir, &["rev-parse", "--verify", "HEAD"]).ok()?.trim().to_owned(),
        changes: 0,
        branch: None,
        upstream: false,
        ahead: 0,
        behind: 0,
        remote_url: output("git", dir, &["remote", "get-url", "origin"]).ok().map(|u| u.trim().to_owned()),
    };
    for line in status.lines() {
        if let Some(header) = line.strip_prefix("## ") {
            // `## main...origin/main [ahead 1, behind 2]`, `## No commits yet on main`.
            let head = header.split(" [").next().unwrap_or(header);
            if head.starts_with("HEAD (") {
                return None;
            }
            state.branch = head.split("...").next().map(str::trim).filter(|b| !b.is_empty()).map(str::to_owned);
            if head.contains("...") {
                state.upstream = true;
            }
            if let Some((_, rest)) = header.split_once('[') {
                for part in rest.trim_end_matches(']').split(',') {
                    let part = part.trim();
                    if let Some(n) = part.strip_prefix("ahead ") {
                        state.ahead = n.trim().parse().unwrap_or(0);
                    } else if let Some(n) = part.strip_prefix("behind ") {
                        state.behind = n.trim().parse().unwrap_or(0);
                    }
                }
            }
        } else if !line.is_empty() {
            state.changes += 1;
        }
    }
    Some(state)
}

/// Один шаг сценария выпуска. Исполняет его не ядро, а вызывающий
/// ([`run_steps`] принимает исполнителя), поэтому шаг — только данные.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Write { path: PathBuf, text: String },
    Run { dir: PathBuf, program: String, args: Vec<String> },
    Package { exes: Vec<(String, PathBuf)>, version: Version, out: PathBuf },
    Publish { repo: String, tag: String, notes: String, prerelease: bool, out: PathBuf },
}

impl Step {
    /// Одна строка для плана и журнала.
    pub fn describe(&self) -> String {
        match self {
            Step::Write { path, .. } => format!("write {}", path.display()),
            Step::Run { program, args, .. } => format!("{} {}", program, args.join(" ")),
            Step::Package { version, out, .. } => format!("package v{version} → {}", out.display()),
            Step::Publish { repo, tag, .. } => format!("publish {repo} {tag}"),
        }
    }
}

/// Вход построения сценария выпуска (всё, что мастер знает к этому моменту).
pub struct PlanInput {
    pub dir: PathBuf,
    pub branch: String,
    pub upstream: bool,
    pub mode: Mode,
    pub version: Version,
    pub edits: Vec<FileEdit>,
    pub notes: String,
    /// Выбранные бинарники: имя и пакет.
    pub bins: Vec<(String, String)>,
    pub target_dir: PathBuf,
    pub repo: Option<String>,
}

/// Сценарий выпуска по порядку egui-мастера: правки манифестов → lock → (не-CI:
/// сборка и упаковка до коммита) → заметки файлом → коммит → тег → push →
/// публикация Release только в режиме загрузки.
pub fn build_steps(input: PlanInput) -> Vec<Step> {
    let PlanInput { dir, branch, upstream, mode, version, edits, notes, bins, target_dir, repo } = input;
    let s = |x: &str| x.to_owned();
    let tag = format!("v{version}");
    let work = target_dir.join("anvil-release");
    let out = work.join(&tag);
    let notes_file = work.join(format!("{tag}.md"));
    let mut steps: Vec<Step> =
        edits.iter().map(|e| Step::Write { path: e.path.clone(), text: e.text.clone() }).collect();
    steps.push(Step::Run {
        dir: dir.clone(),
        program: s("cargo"),
        args: vec![s("update"), s("--workspace"), s("--offline")],
    });
    if mode != Mode::Ci {
        let mut args = vec![s("build"), s("--release")];
        let mut packages: Vec<String> = Vec::new();
        for (bin, package) in &bins {
            args.extend([s("-p"), package.clone()]);
            args.extend([s("--bin"), bin.clone()]);
            if !packages.contains(package) {
                packages.push(package.clone());
            }
        }
        steps.push(Step::Run { dir: dir.clone(), program: s("cargo"), args });
        let suffix = std::env::consts::EXE_SUFFIX;
        let exes = bins
            .iter()
            .map(|(bin, _)| (bin.clone(), target_dir.join("release").join(format!("{bin}{suffix}"))))
            .collect();
        steps.push(Step::Package { exes, version: version.clone(), out: out.clone() });
    }
    steps.push(Step::Write { path: notes_file.clone(), text: notes.clone() });
    steps.push(Step::Run { dir: dir.clone(), program: s("git"), args: vec![s("add"), s("-u")] });
    steps.push(Step::Run {
        dir: dir.clone(),
        program: s("git"),
        args: vec![s("commit"), s("-m"), format!("Release {tag}")],
    });
    steps.push(Step::Run {
        dir: dir.clone(),
        program: s("git"),
        args: vec![
            s("tag"),
            s("-a"),
            tag.clone(),
            s("--cleanup=verbatim"),
            s("-F"),
            notes_file.to_string_lossy().into_owned(),
        ],
    });
    if mode != Mode::Local || upstream {
        steps.push(Step::Run {
            dir: dir.clone(),
            program: s("git"),
            args: vec![s("push"), s("--atomic"), s("origin"), branch, tag.clone()],
        });
    }
    if mode == Mode::Upload
        && let Some(repo) = repo
    {
        steps.push(Step::Publish { repo, tag, notes, prerelease: version.is_prerelease(), out });
    }
    steps
}

/// Итог исполнения сценария: журнал успешных шагов и первый упавший.
#[derive(Debug, Clone, PartialEq)]
pub struct RunOutcome {
    pub log: Vec<String>,
    pub failed: Option<String>,
}

impl RunOutcome {
    pub fn done(&self) -> bool {
        self.failed.is_none()
    }
}

/// Исполнить шаги по порядку исполнителем вызывающего; первый отказ останавливает
/// сценарий (наружу ничего не уходит после упавшей сборки — как в egui-мастере).
pub fn run_steps<F: FnMut(&Step) -> Result<String, String>>(steps: &[Step], mut exec: F) -> RunOutcome {
    let mut outcome = RunOutcome { log: Vec::new(), failed: None };
    for step in steps {
        match exec(step) {
            Ok(line) => outcome.log.push(format!("{} — {}", step.describe(), line)),
            Err(error) => {
                outcome.failed = Some(format!("{}: {error}", step.describe()));
                break;
            }
        }
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    #[test]
    fn bumps_and_base() {
        assert_eq!(bump(&v("0.3.1"), Bump::Patch).to_string(), "0.3.2");
        assert_eq!(bump(&v("0.3.1"), Bump::Minor).to_string(), "0.4.0");
        assert_eq!(bump(&v("0.3.1"), Bump::Major).to_string(), "1.0.0");
        assert_eq!(bump(&v("1.0.0-rc.1"), Bump::Patch).to_string(), "1.0.0");
        // В Cargo.toml 0.1.0, а тег уже v0.3.0 — считать от тега.
        assert_eq!(base(Some("0.1.0"), Some("v0.3.0")).to_string(), "0.3.0");
        assert_eq!(base(Some("0.2.0"), None).to_string(), "0.2.0");
    }

    #[test]
    fn manifest_versions_and_path_dependencies() {
        let text = r#"[workspace]
members = ["crates/*"]

[workspace.package]
version = "0.1.0"   # общая версия
edition = "2024"

[package]
name = "app"
version.workspace = true

[dependencies]
core = { version = "0.1.0", path = "crates/core" }
serde = "0.1.0"
other = { version = "0.1.0" }

[target.'cfg(windows)'.dependencies]
winhelp = { path = "crates/winhelp", version = "=0.1.0" }
"#;
        let (out, what) = edit_manifest(text, "0.1.0", "0.2.0").unwrap().unwrap();
        assert!(out.contains(r#"version = "0.2.0"   # общая версия"#), "оформление и комментарий на месте:\n{out}");
        assert!(out.contains(r#"core = { version = "0.2.0", path = "crates/core" }"#));
        assert!(out.contains(r#"serde = "0.1.0""#), "внешние зависимости не трогаются");
        assert!(out.contains(r#"other = { version = "0.1.0" }"#), "без path — не своя");
        assert!(out.contains(r#"version = "=0.2.0""#));
        assert!(out.contains("version.workspace = true"));
        assert_eq!(
            what,
            ["workspace.package.version", "dependencies.core", "target.cfg(windows).dependencies.winhelp"]
        );
        assert!(edit_manifest("[package]\nname = \"x\"\nversion = \"9.9.9\"\n", "0.1.0", "0.2.0").unwrap().is_none());
    }

    #[test]
    fn package_by_convention() {
        let dir = std::env::temp_dir().join(format!("anvil-release-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("demo.exe");
        std::fs::write(&exe, b"binary").unwrap();
        let files = package(&[("demo".into(), exe)], &v("0.2.1"), &dir.join("out")).unwrap();
        let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, [anvil_update::asset_name("demo", &v("0.2.1")), "SHA256SUMS".into()]);
        let sums = std::fs::read_to_string(&files[1]).unwrap();
        assert_eq!(
            anvil_update::expected_sum(&sums, &names[0]),
            Some(anvil_update::install::sha256(&files[0]).unwrap())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn plan(mode: Mode) -> PlanInput {
        PlanInput {
            dir: PathBuf::from("proj"),
            branch: "main".into(),
            upstream: true,
            mode,
            version: v("0.4.0"),
            edits: vec![FileEdit { path: PathBuf::from("proj/Cargo.toml"), text: "x".into(), what: vec![] }],
            notes: "## v0.4.0\n".into(),
            bins: vec![("demo".into(), "demo-pkg".into())],
            target_dir: PathBuf::from("proj/target"),
            repo: Some("owner/repo".into()),
        }
    }

    #[test]
    fn build_steps_order_and_modes() {
        let lines: Vec<String> = build_steps(plan(Mode::Upload)).iter().map(Step::describe).collect();
        let joined = lines.join("\n");
        // Сборка и упаковка — до коммита и тега.
        assert!(joined.find("cargo build").unwrap() < joined.find("git commit").unwrap(), "{joined}");
        assert!(joined.contains("cargo update --workspace --offline"), "{joined}");
        assert!(joined.contains("publish owner/repo v0.4.0"), "{joined}");
        // CI: без локальной сборки и упаковки, тег ставит Anvil.
        let ci = build_steps(plan(Mode::Ci));
        assert!(!ci.iter().any(|s| matches!(s, Step::Package { .. } | Step::Publish { .. })));
        assert!(
            ci.iter().any(|s| matches!(s, Step::Run { args, .. } if args.first().map(String::as_str) == Some("push")))
        );
        // Локальный без upstream — без push, с upstream — с push.
        let mut local = plan(Mode::Local);
        local.upstream = false;
        assert!(!build_steps(local).iter().any(|s| s.describe().contains("push")));
    }

    #[test]
    fn run_steps_on_substitute_stops_at_failure() {
        let steps = build_steps(plan(Mode::Local));
        let mut calls = 0;
        let outcome = run_steps(&steps, |step| {
            calls += 1;
            if step.describe().contains("cargo build") { Err("broken".into()) } else { Ok("ok".into()) }
        });
        assert!(!outcome.done());
        assert!(outcome.failed.unwrap().contains("cargo build"));
        // Шаги после упавшей сборки не исполнялись.
        assert_eq!(calls, 3);
        let outcome = run_steps(&steps, |_| Ok("ok".into()));
        assert!(outcome.done() && outcome.log.len() == steps.len());
    }

    #[test]
    fn repos_and_git_state() {
        assert_eq!(github_repo("https://github.com/owner/repo.git").as_deref(), Some("owner/repo"));
        assert_eq!(github_repo("git@github.com:owner/repo").as_deref(), Some("owner/repo"));
        assert_eq!(github_repo("https://example.com/owner/repo"), None);
        assert_eq!(mode_of(true, true), Mode::Ci);
        assert_eq!(mode_of(true, false), Mode::Upload);
        assert_eq!(mode_of(false, true), Mode::Local);
        let dir = std::env::temp_dir().join(format!("anvil-release-nogit-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(git_state(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_snapshot_detects_changes() {
        let edits = vec![FileEdit { path: PathBuf::from("Cargo.toml"), text: "new".into(), what: vec![] }];
        let read = |p: &Path| (p == Path::new("Cargo.toml")).then(|| "old".to_owned());
        let snapshot = snapshot_plan(&edits, &read);
        assert_eq!(snapshot[0].before_hash, hash_text("old"));
        assert!(!plan_is_stale(&snapshot, &read));
        // Файл изменился после плана — устарел; исчез — тоже.
        assert!(plan_is_stale(&snapshot, &|_| Some("someone edited".into())));
        assert!(plan_is_stale(&snapshot, &|_| None));
    }

    #[test]
    fn packaged_files_lists_archives_and_sums() {
        let dir = std::env::temp_dir().join(format!("anvil-release-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["b-0.2.0-windows-x64.zip", "SHA256SUMS", "a-0.2.0-windows-x64.zip", "notes.md"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        let files = packaged_files(&dir);
        let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["SHA256SUMS", "a-0.2.0-windows-x64.zip", "b-0.2.0-windows-x64.zip"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
