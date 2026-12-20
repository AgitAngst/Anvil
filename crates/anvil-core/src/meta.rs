//! Сведения о Rust-проекте из `cargo metadata` — общий локальный источник обеих
//! оболочек (только чтение файлов проекта; cargo зовётся с `--offline --no-deps`,
//! сеть не используется, проект не собирается и не запускается).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Meta {
    pub version: Option<String>,
    pub description: Option<String>,
    pub repository: Option<String>,
    /// Пакетов в workspace; 1 — обычный проект.
    pub packages: usize,
    /// Запускаемые бинарники: имя и пакет.
    pub bins: Vec<Bin>,
    /// Куда cargo кладёт сборку (`target`, если не переопределено).
    pub target_dir: PathBuf,
    /// Репозиторий выпусков (`owner/name`), если выпуски публикуются не в сам проект: закрытый код
    /// выходит в отдельный публичный репозиторий, например `example/lantern-releases`. Берётся из workflow выпуска.
    pub releases_repo: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bin {
    pub name: String,
    pub package: String,
    /// Оконная программа: в её исходнике `windows_subsystem = "windows"`. Иначе консольная.
    pub gui: bool,
    /// Что пакет сам сказал о себе в `[package.metadata.anvil]`.
    pub hint: BinHint,
}

/// `[package.metadata.anvil]` в `Cargo.toml` пакета: поправить догадку Anvil. Всё необязательно.
///
/// ```toml
/// [package.metadata.anvil]
/// role = "service"    # program | service | tool
/// name = "Lantern"    # имя на Пульте
/// hidden = true       # не показывать на Пульте
/// ```
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct BinHint {
    pub role: Option<String>,
    pub name: Option<String>,
    pub hidden: bool,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    #[serde(default)]
    target_directory: PathBuf,
}

#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
    description: Option<String>,
    repository: Option<String>,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    #[serde(default)]
    metadata: Option<PackageMetadata>,
}

#[derive(Deserialize, Default)]
struct PackageMetadata {
    #[serde(default)]
    anvil: Option<BinHint>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    #[serde(default)]
    src_path: PathBuf,
}

/// Команда без мелькающего окна консоли и без ожидания ввода (как `run` в egui-крейте).
fn command(program: &str, dir: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(dir).stdin(Stdio::null());
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    // Без окна консоли на Windows; флаги создания ставит anvil-platform.
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    cmd
}

/// Сведения о проекте. Без сети: `--no-deps --offline`, cargo не лезет в реестр.
pub fn meta(dir: &Path) -> Result<Meta, String> {
    meta_inner(dir, false)
}

/// То же, но с `--locked`: cargo не создаёт и не обновляет `Cargo.lock` ни при
/// каких обстоятельствах. Это путь GPUI-оболочки (явный read-only режим);
/// egui-оболочка по-прежнему зовёт обычный [`meta`] — её поведение не меняется.
pub fn meta_locked(dir: &Path) -> Result<Meta, String> {
    meta_inner(dir, true)
}

fn meta_inner(dir: &Path, locked: bool) -> Result<Meta, String> {
    let mut cmd = command("cargo", dir);
    cmd.args(["metadata", "--no-deps", "--offline"]);
    if locked {
        cmd.arg("--locked");
    }
    let out = cmd.arg("--format-version").arg("1").output().map_err(|e| format!("cargo: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        return Err(err.lines().find(|l| !l.trim().is_empty()).unwrap_or("error").trim().to_owned());
    }
    let json = String::from_utf8_lossy(&out.stdout).into_owned();
    let metadata: Metadata = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    Ok(Meta { releases_repo: releases_repo(dir), ..summarize(dir, metadata) })
}

/// Куда публикуются выпуски, если не в сам репозиторий: `repository: owner/name` у вызова общего
/// workflow выпуска семьи (`rust-release.yml`) в `.github/workflows`.
pub fn releases_repo(dir: &Path) -> Option<String> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join(".github").join("workflows"))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "yml" || e == "yaml"))
        .collect();
    files.sort();
    files.iter().find_map(|file| workflow_releases_repo(&std::fs::read_to_string(file).ok()?))
}

fn workflow_releases_repo(text: &str) -> Option<String> {
    if !text.lines().any(|l| l.trim_start().starts_with("uses:") && l.contains("rust-release.yml")) {
        return None;
    }
    text.lines().find_map(|line| {
        let value = line.trim().strip_prefix("repository:")?;
        let value = value.split(" #").next()?.trim().trim_matches(['"', '\'']);
        let slug = value.split('/').count() == 2 && !value.contains('$') && !value.contains(' ');
        slug.then(|| value.to_owned())
    })
}

fn summarize(dir: &Path, metadata: Metadata) -> Meta {
    let metadata_target = metadata.target_directory;
    let packages = metadata.packages;
    // Главный пакет: корневой, а в workspace без корня — названный как папка (`Anvil` → `anvil`).
    // Сведения берутся у него, а чего у него нет — у первого пакета, у кого это заполнено.
    let folder = dir.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let root = packages
        .iter()
        .find(|p| p.manifest_path.parent().is_some_and(|d| same_dir(d, dir)))
        .or_else(|| packages.iter().find(|p| p.name.to_lowercase() == folder))
        // Основной клиент в отдельном workspace; версия резервного совпадает с ним.
        .or_else(|| {
            packages.iter().find(|p| p.name == "anvil-egui" && p.manifest_path.ends_with("crates/anvil/Cargo.toml"))
        });
    let pick = |f: fn(&Package) -> Option<&String>| {
        root.and_then(f).or_else(|| packages.iter().find_map(f)).map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
    };
    // Версия: у главного пакета, иначе — та, что встречается чаще (в workspace обычно общая).
    let version = root.map(|p| p.version.clone()).or_else(|| {
        let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
        for p in &packages {
            *votes.entry(p.version.as_str()).or_default() += 1;
        }
        votes.into_iter().max_by_key(|(_, n)| *n).map(|(v, _)| v.to_owned())
    });
    let mut bins: Vec<Bin> = packages
        .iter()
        .flat_map(|p| {
            let hint = p.metadata.as_ref().and_then(|m| m.anvil.clone()).unwrap_or_default();
            p.targets.iter().filter(|t| t.kind.iter().any(|k| k == "bin")).map(move |t| Bin {
                name: t.name.clone(),
                package: p.name.clone(),
                gui: declares_gui(&t.src_path),
                hint: hint.clone(),
            })
        })
        .collect();
    bins.sort_by(|a, b| a.name.cmp(&b.name));
    Meta {
        version,
        description: pick(|p| p.description.as_ref()),
        repository: pick(|p| p.repository.as_ref()),
        packages: packages.len(),
        bins,
        target_dir: if metadata_target.as_os_str().is_empty() { dir.join("target") } else { metadata_target },
        releases_repo: None,
    }
}

/// Одна ли это папка: cargo и проводник могут по-разному писать регистр и разделители.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

/// Оконная ли программа: в корне её исходника есть `windows_subsystem = "windows"` (обычно под
/// `cfg_attr(not(debug_assertions), …)`). Смотрится только начало файла — атрибут стоит там.
fn declares_gui(src: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(src) else { return false };
    let head: String = text.lines().take(60).collect::<Vec<_>>().join("\n");
    head.contains("windows_subsystem") && head.contains("\"windows\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releases_repo_from_release_workflow() {
        let lantern = r#"# Выпуск идёт в отдельный публичный репозиторий
# example/lantern-releases.
on:
  push:
    tags: ["v*"]
jobs:
  release:
    uses: AgitAngst/Anvil/.github/workflows/rust-release.yml@kit-v0.2.0
    with:
      bins: lantern-desktop lantern-admin
      repository: example/lantern-releases
"#;
        assert_eq!(workflow_releases_repo(lantern).as_deref(), Some("example/lantern-releases"));
        // Свой репозиторий — поля нет.
        let own = "jobs:\n  release:\n    uses: ./.github/workflows/rust-release.yml\n    with:\n      app: anvil\n";
        assert_eq!(workflow_releases_repo(own), None);
        // Сам общий workflow: поле — описание входа или выражение, а не адрес.
        let shared = "on:\n  workflow_call:\n    inputs:\n      repository:\n        type: string\n\
            steps:\n  - run: $repo = '${{ inputs.repository }}'\n";
        assert_eq!(workflow_releases_repo(shared), None);
        // Чужой workflow с `repository:` — не про выпуски семьи.
        let other = "steps:\n  - uses: actions/checkout@v4\n    with:\n      repository: someone/else\n";
        assert_eq!(workflow_releases_repo(other), None);
    }

    fn package(name: &str, dir: &str, version: &str, kinds: &[(&str, &str)]) -> Package {
        Package {
            name: name.into(),
            version: version.into(),
            description: None,
            repository: None,
            manifest_path: PathBuf::from(dir).join("Cargo.toml"),
            targets: kinds
                .iter()
                .map(|(n, k)| Target { name: (*n).into(), kind: vec![(*k).into()], src_path: PathBuf::new() })
                .collect(),
            metadata: None,
        }
    }

    #[test]
    fn virtual_workspace_takes_common_version_and_all_bins() {
        let root = Path::new("/w");
        let meta = summarize(
            root,
            Metadata {
                packages: vec![
                    package("core", "/w/crates/core", "0.3.0", &[("core", "lib")]),
                    package("desktop", "/w/crates/desktop", "0.3.0", &[("lantern-desktop", "bin")]),
                    package("server", "/w/crates/server", "0.3.0", &[("lantern-server", "bin"), ("smoke", "example")]),
                ],
                target_directory: PathBuf::from("/w/target"),
            },
        );
        assert_eq!(meta.version.as_deref(), Some("0.3.0"));
        assert_eq!(meta.packages, 3);
        let bins: Vec<&str> = meta.bins.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(bins, ["lantern-desktop", "lantern-server"]);
        assert_eq!(meta.target_dir, PathBuf::from("/w/target"));
    }

    #[test]
    fn package_named_like_folder_speaks_for_workspace() {
        let mut kit = package("anvil-ui", "/x/Anvil/crates/anvil-ui", "0.1.0", &[]);
        kit.description = Some("Набор".into());
        let mut app = package("anvil", "/x/Anvil/crates/anvil", "0.1.0", &[("anvil", "bin")]);
        app.description = Some("Командный центр".into());
        let meta =
            summarize(Path::new("/x/Anvil"), Metadata { packages: vec![kit, app], target_directory: PathBuf::new() });
        assert_eq!(meta.description.as_deref(), Some("Командный центр"));
    }

    #[test]
    fn desktop_workspace_reports_app_version() {
        let app = package("anvil-egui", "/x/Anvil/crates/anvil", "2.0.0", &[("anvil-egui", "bin")]);
        let kit = package("anvil-ui", "/x/Anvil/crates/anvil-ui", "3.0.0", &[]);
        let meta =
            summarize(Path::new("/x/Anvil"), Metadata { packages: vec![kit, app], target_directory: PathBuf::new() });
        assert_eq!(meta.version.as_deref(), Some("2.0.0"));
    }

    #[test]
    fn gui_and_hints_are_read() {
        let dir = std::env::temp_dir().join(format!("anvil-registry-gui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gui = dir.join("gui.rs");
        std::fs::write(
            &gui,
            "//! doc\n#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]\nfn main() {}\n",
        )
        .unwrap();
        let console = dir.join("console.rs");
        std::fs::write(&console, "fn main() {}\n").unwrap();
        assert!(declares_gui(&gui));
        assert!(!declares_gui(&console));
        assert!(!declares_gui(&dir.join("missing.rs")));
        std::fs::remove_dir_all(&dir).unwrap();

        let json = r#"{"packages":[{"name":"lantern-bot","version":"0.4.0","manifest_path":"/a/Cargo.toml",
            "targets":[{"name":"lantern-bot","kind":["bin"],"src_path":"/a/src/main.rs"}],
            "metadata":{"anvil":{"role":"service","name":"Бот"}}}],"target_directory":"/a/target"}"#;
        let metadata: Metadata = serde_json::from_str(json).unwrap();
        let meta = summarize(Path::new("/a"), metadata);
        assert_eq!(meta.bins[0].hint.role.as_deref(), Some("service"));
        assert_eq!(meta.bins[0].hint.name.as_deref(), Some("Бот"));
    }

    #[test]
    fn root_package_wins() {
        let mut root_pkg = package("app", "/p", "1.2.0", &[("app", "bin")]);
        root_pkg.description = Some("Главный".into());
        let mut other = package("helper", "/p/helper", "0.1.0", &[]);
        other.description = Some("Помощник".into());
        let meta =
            summarize(Path::new("/p"), Metadata { packages: vec![other, root_pkg], target_directory: PathBuf::new() });
        assert_eq!(meta.description.as_deref(), Some("Главный"));
    }
}
