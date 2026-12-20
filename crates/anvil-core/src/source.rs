//! Общий локальный источник проектов для Пульта: скан папок из настроек, сведения
//! cargo и движков с диска — только чтение. Сеть не используется (`cargo metadata`
//! с `--offline --locked --no-deps`: lockfile никогда не создаётся и не обновляется),
//! проекты не строятся и не запускаются, git не опрашивается:
//! для Пульта нужен только сам факт «папка не под git» (нет `.git`).
//! egui-оболочка этот же скан использует в фоновом потоке (`worker`), а Пульт
//! egui собирает предметы из тех же входов через адаптер `deck::items`.

use std::path::{Path, PathBuf};

use crate::config::Config;
use crate::deck::{BinInput, Kind, ProjectInput};
use crate::meta;

/// Папки проектов включённых видов: сам корень, если он проект, и его прямые подпапки-проекты.
/// Пути приводятся к каноническому виду, чтобы один проект не попал дважды.
pub fn scan(roots: &[PathBuf], kinds: &[String]) -> Vec<(PathBuf, Kind)> {
    let wanted = |dir: &Path| Kind::detect(dir).filter(|k| kinds.iter().any(|w| w.eq_ignore_ascii_case(k.code())));
    let mut found = Vec::new();
    for root in roots {
        if let Some(kind) = wanted(root) {
            found.push((root.clone(), kind));
            continue;
        }
        let Ok(entries) = std::fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
            if !hidden
                && path.is_dir()
                && let Some(kind) = wanted(&path)
            {
                found.push((path, kind));
            }
        }
    }
    found.sort_by_key(|(p, _)| p.to_string_lossy().to_lowercase());
    found.dedup_by_key(|(p, _)| p.to_string_lossy().to_lowercase());
    found
}

/// Одна ли это папка: cargo и проводник могут по-разному писать регистр и разделители.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    meta::same_dir(a, b)
}

/// Версия Godot из `config/features=PackedStringArray("4.7", "Forward Plus")` — первый элемент,
/// похожий на номер версии.
pub fn godot_version(project: &str) -> Option<String> {
    let line = project.lines().find(|l| l.trim_start().starts_with("config/features="))?;
    line.split('"').skip(1).step_by(2).find(|v| v.chars().next().is_some_and(|c| c.is_ascii_digit())).map(str::to_owned)
}

/// Версия Unity из `ProjectSettings/ProjectVersion.txt`.
pub fn unity_version(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("m_EditorVersion:"))
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Версия движка проекта с диска. Для Rust и просто git — смысл не имеет (`None` снаружи).
fn engine_version(dir: &Path, kind: Kind) -> Option<String> {
    match kind {
        Kind::Godot => {
            let text = std::fs::read_to_string(dir.join("project.godot")).unwrap_or_default();
            godot_version(&text)
        }
        Kind::Unity => {
            let text =
                std::fs::read_to_string(dir.join("ProjectSettings").join("ProjectVersion.txt")).unwrap_or_default();
            unity_version(&text)
        }
        Kind::Rust | Kind::Git => None,
    }
}

/// Входы Пульта из настроек и диска: скрытые проекты (`config.hidden`) вырезаны —
/// как `visible()` в egui-приложении. Неизвестное/unreadable по-прежнему честно:
/// Rust без успешной `cargo metadata` даёт `bins = None` (предметов не будет),
/// Godot/Unity всегда «прочитаны» (version может быть `None`).
pub fn project_inputs(config: &Config) -> Vec<ProjectInput> {
    inputs_with_targets(config).0
}

/// Сохранить пути сборки из того же обхода, без повторных вызовов cargo при обновлении процессов.
pub fn inputs_with_targets(config: &Config) -> (Vec<ProjectInput>, std::collections::HashMap<PathBuf, PathBuf>) {
    let mut targets = std::collections::HashMap::new();
    let mut out = Vec::new();
    for (path, kind) in scan(&config.roots, &config.kinds) {
        if config.hidden.iter().any(|h| same_dir(h, &path)) {
            continue;
        }
        let no_git = !path.join(".git").exists();
        let icon_name = config.project(&path).icon;
        let input = match kind {
            Kind::Rust => ProjectInput {
                path: path.clone(),
                kind,
                bins: meta::meta_locked(&path).ok().map(|m| {
                    targets.insert(path.clone(), m.target_dir);
                    m.bins
                        .into_iter()
                        .map(|b| BinInput {
                            name: b.name,
                            gui: b.gui,
                            role_hint: b.hint.role,
                            name_hint: b.hint.name,
                            hidden: b.hint.hidden,
                        })
                        .collect()
                }),
                engine_version: None,
                no_git,
                icon_name,
            },
            Kind::Godot | Kind::Unity => ProjectInput {
                path: path.clone(),
                kind,
                bins: None,
                engine_version: Some(engine_version(&path, kind)),
                no_git,
                icon_name,
            },
            Kind::Git => ProjectInput { path: path.clone(), kind, bins: None, engine_version: None, no_git, icon_name },
        };
        out.push(input);
    }
    (out, targets)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deck::{Group, items_from_inputs};

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// Вымышленное дерево на диске: корень -> rust(crate), godot, unity, git.
    fn fixture(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("anvil-source-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lantern = root.join("lantern");
        write(
            &lantern.join("Cargo.toml"),
            "[package]\nname = \"lantern\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
             [package.metadata.anvil]\nname = \"Demo App\"\n\n\
             [[bin]]\nname = \"demoapp-desktop\"\npath = \"src/main.rs\"\n\n\
             [[bin]]\nname = \"demoapp-server\"\npath = \"src/bin/server.rs\"\n\n\
             [[bin]]\nname = \"demoapp-tool\"\npath = \"src/bin/tool.rs\"\n",
        );
        write(
            &lantern.join("src/main.rs"),
            "#![cfg_attr(not(debug_assertions), windows_subsystem = \"windows\")]\nfn main() {}\n",
        );
        write(&lantern.join("src/bin/server.rs"), "fn main() {}\n");
        write(&lantern.join("src/bin/tool.rs"), "fn main() {}\n");
        write(
            &root.join("iqube").join("project.godot"),
            "config/name=\"Iqube\"\nconfig/features=PackedStringArray(\"4.7\", \"Forward Plus\")\n",
        );
        write(
            &root.join("sandbox").join("ProjectSettings").join("ProjectVersion.txt"),
            "m_EditorVersion: 2021.3.45f2\n",
        );
        write(&root.join("plain").join(".git").join("HEAD"), "ref: refs/heads/main\n");
        root
    }

    #[test]
    fn scan_and_inputs_from_disk() {
        let root = fixture("scan");
        let config = Config { roots: vec![root.clone()], ..Config::default() };
        let inputs = project_inputs(&config);
        let kinds: Vec<Kind> = inputs.iter().map(|i| i.kind).collect();
        // scan сортирует по нижнему регистру пути; git-проект отсеян kinds по умолчанию.
        assert_eq!(kinds, [Kind::Godot, Kind::Rust, Kind::Unity]);
        let items = items_from_inputs(&inputs);
        let got: Vec<(&str, Group, &str)> =
            items.iter().map(|i| (i.name.as_str(), i.group, i.caption.as_str())).collect();
        assert_eq!(
            got,
            [
                ("Iqube", Group::Games, "Godot 4.7"),
                ("Demo App", Group::Programs, "demoapp-desktop"),
                // Имя из хинта пакета — ко всем его бинарям, как в egui (семантика сохранена).
                ("Demo App", Group::Services, ""),
                ("Sandbox", Group::Games, "Unity 2021.3.45f2"),
            ]
        );
        assert!(items.iter().all(|i| i.no_git));
        // `--locked` в GPUI-пути: без lockfile проект виден, а lockfile не появляется.
        assert!(!root.join("lantern").join("Cargo.lock").exists(), "metadata не создала lock");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn locked_metadata_keeps_existing_lockfile_untouched() {
        let root = fixture("withlock");
        let lock = root.join("lantern").join("Cargo.lock");
        let text = "# This file is automatically @generated by Cargo.\n# It is not intended for manual editing.\nversion = 3\n\n[[package]]\nname = \"lantern\"\nversion = \"0.1.0\"\n";
        write(&lock, text);
        let config = Config { roots: vec![root.clone()], ..Config::default() };
        let items = items_from_inputs(&project_inputs(&config));
        assert!(items.iter().any(|i| i.name == "Demo App"), "с существующим lock проект виден: {items:?}");
        assert_eq!(std::fs::read_to_string(&lock).unwrap(), text, "lock не тронут");
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn hidden_project_is_skipped() {
        let root = fixture("hidden");
        let mut config = Config { roots: vec![root.clone()], ..Config::default() };
        config.hidden = vec![root.join("LANTERN")];
        let items = items_from_inputs(&project_inputs(&config));
        assert!(items.iter().all(|i| i.name != "Demo App"));
        assert!(!items.is_empty());
        std::fs::remove_dir_all(&root).ok();
    }
}
