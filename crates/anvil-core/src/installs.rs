//! Установленные программы: `%LOCALAPPDATA%\Programs\<бинарник>\versions\<версия>` и `current`.
//! Расклад общий с `anvil-update` — что бы ни поставило версию, Anvil или сама программа, её видно.
//! Общий снимок обеих оболочек (egui-адаптер делегирует сюда): только чтение и уборка своих
//! временных папок; данные программ (`%APPDATA%\…`) здесь не живут и не трогаются никогда.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Установка одного бинарника.
#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub root: PathBuf,
    /// Активная версия — куда указывает `current`.
    pub current: Option<String>,
    /// Все версии, свежие первыми: имя папки и время появления.
    pub versions: Vec<(String, i64)>,
}

pub fn programs_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(".")).join("Programs")
}

pub fn root(bin: &str) -> PathBuf {
    programs_dir().join(bin)
}

/// Что установлено для бинарника; `None` — не установлен.
pub fn scan(bin: &str) -> Option<Installed> {
    let programs = programs_dir();
    sweep_removed(&programs);
    if programs.join(bin).join("versions").is_dir() {
        sweep_leftovers(&programs.join(bin));
    }
    scan_at(&programs, bin)
}

/// Фоновый опрос Пульта не должен убирать файлы работающего установщика.
pub fn inspect(bin: &str) -> Option<Installed> {
    scan_at(&programs_dir(), bin)
}

fn scan_at(programs: &Path, bin: &str) -> Option<Installed> {
    let root = programs.join(bin);
    if !root.join("versions").is_dir() {
        return None;
    }
    Some(Installed { current: current_version(&root), versions: versions(&root), root })
}

/// Убрать папки, которые установщик увёл с глаз переименованием, но не успел стереть:
/// `.<имя>.removed-<время>` рядом с установками (как в `anvil-update`).
fn sweep_removed(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') && name.contains(".removed-") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Убрать забытые временные папки установки (`.anvil-update`, `.stage-…`, `.anvil-stage`).
/// Только старше десяти минут — свежая может принадлежать идущей прямо сейчас установке.
fn sweep_leftovers(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let temporary = name == ".anvil-update" || name == ".anvil-stage" || name.starts_with(".stage-");
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() > 600);
        if temporary && old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Установленные версии, свежие первыми (по времени появления папки).
fn versions(root: &Path) -> Vec<(String, i64)> {
    let Ok(entries) = std::fs::read_dir(root.join("versions")) else { return Vec::new() };
    let mut list: Vec<(String, i64)> = entries
        .flatten()
        .filter(|e| e.path().is_dir() && !e.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|e| {
            let at = e.metadata().ok()?.modified().ok()?;
            let secs = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            Some((e.file_name().to_string_lossy().into_owned(), secs))
        })
        .collect();
    list.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    list
}

/// Какая версия сейчас активна: на какую папку указывает `current`.
fn current_version(root: &Path) -> Option<String> {
    let target = std::fs::read_link(root.join("current")).ok()?;
    Some(target.file_name()?.to_string_lossy().into_owned())
}

/// Лежит ли путь внутри папки (без учёта регистра — Windows так и сравнивает).
pub fn inside(path: &Path, root: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").to_lowercase();
    let (path, root) = (norm(path), norm(root));
    path.starts_with(&root) && path[root.len()..].starts_with('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_lists_versions_and_root() {
        let dir = std::env::temp_dir().join(format!("anvil-core-installs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("demo");
        for version in ["0.1.0", "0.2.0"] {
            std::fs::create_dir_all(root.join("versions").join(version)).unwrap();
        }
        std::fs::create_dir_all(root.join("versions").join(".hidden")).unwrap();
        let found = scan_at(&dir, "demo").expect("установка видна");
        assert_eq!(found.root, root);
        assert_eq!(found.current, None, "ссылки current нет — версия неизвестна, но не выдумана");
        let mut names: Vec<&str> = found.versions.iter().map(|(n, _)| n.as_str()).collect();
        names.sort();
        assert_eq!(names, ["0.1.0", "0.2.0"], "временные папки в версии не попадают");
        assert!(found.versions.iter().all(|(_, at)| *at > 0));
        assert_eq!(scan_at(&dir, "missing"), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn paths_and_inside() {
        assert!(root("demo").ends_with("demo"));
        assert!(programs_dir().ends_with("Programs"));
        assert!(inside(Path::new("C:/Users/A/Programs/demo/current/demo.exe"), Path::new("c:/users/a/programs/demo")));
        assert!(!inside(Path::new("C:/Users/A/Programs/demo2/demo.exe"), Path::new("C:/Users/A/Programs/demo")));
    }
}
