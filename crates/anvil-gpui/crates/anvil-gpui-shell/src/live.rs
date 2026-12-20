//! Живой снимок Пульта для GPUI (задача 6.1): процессы, установки с версиями, сборки,
//! движки, трекаемая история и «Недавно» — теми же чтениями, что egui (`ui::deck::look`
//! собирает из `App`, который наполняют фоновые потоки). Решает, как строка выглядит,
//! общее ядро (`deck_state`); здесь только чтение с диска и системного снимка процессов.
//!
//! Неизвестное не выдумывается: чтения нет — записи в снимке нет. Отсутствующая запись
//! внутри снятого снимка значит то же, что в egui после фонового чтения (не установлена,
//! не запущена, метаданных нет); снимка нет вовсе — `live = false` в `DeckSnapshot::default`
//! (демо и старый путь без вызова сюда), и строка честно говорит «неизвестно».

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use anvil_core::config::Config;
use anvil_core::deck::{Item, Kind};
use anvil_core::deck_state as ds;

use super::DeckSnapshot;

/// Снять живой снимок по предметам Пульта и истории запусков.
pub(super) fn snapshot(config: &Config, items: &[Item], runs: &[anvil_core::runs::Run]) -> DeckSnapshot {
    // Процессы: снимок платформы, ключ — имя exe в нижнем регистре без `.exe`.
    let procs = anvil_platform::process::snapshot();
    let mut copies: HashMap<String, Vec<ds::Copy>> = HashMap::new();
    for item in items {
        let Some(bin) = item.bin.as_deref().filter(|b| !b.is_empty()) else { continue };
        if copies.contains_key(bin) {
            continue;
        }
        let list: Vec<ds::Copy> = procs
            .get(&anvil_platform::process::key(bin))
            .map_or_else(Vec::new, |list| {
                list.iter().map(|r| ds::Copy { pid: r.pid, path: r.path.clone(), started: r.started }).collect()
            });
        copies.insert(bin.to_owned(), list);
    }

    // Установки и их версии: скан ядра по каждому различному бинарнику предметов.
    let mut installed: HashMap<String, ds::InstalledState> = HashMap::new();
    let mut versions: HashMap<String, Vec<(String, i64)>> = HashMap::new();
    for &bin in items.iter().filter_map(|i| i.bin.as_deref()).filter(|b| !b.is_empty()).collect::<BTreeSet<_>>() {
        if let Some(found) = anvil_core::installs::scan(bin) {
            versions.insert(bin.to_owned(), found.versions);
            installed.insert(bin.to_owned(), ds::InstalledState { current: found.current, root: found.root });
        }
    }

    // Движки: только Godot/Unity; у остальных предметов записи нет (как `engine = None` в egui).
    let mut engines: HashMap<PathBuf, ds::EngineState> = HashMap::new();
    let mut godot_without_export = false;
    for item in items {
        if matches!(item.kind, Kind::Godot | Kind::Unity) && !engines.contains_key(&item.project) {
            let state = engine_state(&item.project, item.kind);
            godot_without_export |= item.kind == Kind::Godot && state.exported_at.is_none();
            engines.insert(item.project.clone(), state);
        }
    }
    // Запущенные игры Godot: процессы с тем же стволом имени, что у экспорта.
    let mut godot_copies: Vec<ds::Copy> = Vec::new();
    {
        let stems: BTreeSet<String> = engines
            .values()
            .filter_map(|e| e.export.as_deref())
            .filter_map(|exe| exe.file_stem())
            .map(|s| s.to_string_lossy().to_lowercase())
            .collect();
        if !stems.is_empty() {
            for list in procs.values() {
                godot_copies.extend(list.iter().filter(|r| {
                    r.path
                        .as_deref()
                        .and_then(|p| p.file_stem())
                        .is_some_and(|s| stems.contains(&s.to_string_lossy().to_lowercase()))
                }).map(|r| ds::Copy { pid: r.pid, path: r.path.clone(), started: r.started }));
            }
        }
    }
    // Редактор Godot нужен виду строки лишь когда экспорта нет; ищем лениво, как egui кэширует.
    let godot_found = godot_without_export && godot_editor_found(config.godot.as_deref());

    // Сборки из кода: `target` из cargo-метаданных проекта и время release-exe.
    // Хеш из `builds.json` сюда не завезён (пути конфига у снимка нет) — метка честно
    // остаётся датой файла, как запасная ветка egui без хеша.
    let mut targets: HashMap<PathBuf, PathBuf> = HashMap::new();
    let mut built: HashMap<String, String> = HashMap::new();
    {
        let mut metas: HashMap<PathBuf, Option<PathBuf>> = HashMap::new();
        for item in items.iter().filter(|i| i.kind == Kind::Rust) {
            if !metas.contains_key(&item.project) {
                let target = anvil_core::meta::meta_locked(&item.project).ok().map(|m| m.target_dir);
                metas.insert(item.project.clone(), target);
            }
        }
        for (project, target) in &metas {
            if let Some(target) = target {
                targets.insert(project.clone(), target.clone());
            }
        }
        for item in items {
            let Some(bin) = item.bin.as_deref().filter(|b| !b.is_empty()) else { continue };
            let Some(Some(target)) = metas.get(&item.project) else { continue };
            let exe = target.join("release").join(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
            if let Some(at) = modified(&exe) {
                built.insert(bin.to_owned(), anvil_core::i18n::date(at));
            }
        }
    }

    // История: трекаемые и «Недавно» — все запуски, включая предметы вне текущих `items` (T11);
    // невиденное падение на предмет — последний по времени (бейдж строки, T10-J).
    let tracked: Vec<ds::Tracked> = runs
        .iter()
        .map(|r| ds::Tracked {
            pid: r.pid,
            profile: r.profile.clone(),
            source: r.source.clone(),
            from_code: r.from_code,
            running: r.running(),
        })
        .collect();
    let recent_runs: Vec<ds::RecentRun> = runs
        .iter()
        .map(|r| ds::RecentRun {
            key: r.key.clone(),
            name: r.name.clone(),
            profile: r.profile.clone(),
            source: r.source.clone(),
            started: r.started,
            ended: r.ended,
            code_text: r.code.map(anvil_core::runs::code_text),
            end: match r.end {
                anvil_core::runs::End::Running => ds::RecentEnd::Running,
                anvil_core::runs::End::Closed => ds::RecentEnd::Closed,
                anvil_core::runs::End::Crashed => ds::RecentEnd::Crashed,
                anvil_core::runs::End::Stopped => ds::RecentEnd::Stopped,
                anvil_core::runs::End::Lost => ds::RecentEnd::Lost,
            },
        })
        .collect();
    let mut crash_best: HashMap<String, (i64, String)> = HashMap::new();
    for r in runs.iter().filter(|r| r.end == anvil_core::runs::End::Crashed && !r.seen) {
        let at = r.ended.unwrap_or(r.started);
        match crash_best.get(&r.key) {
            Some((best, _)) if at < *best => {}
            _ => {
                crash_best.insert(r.key.clone(), (at, r.profile.clone()));
            }
        }
    }
    let crash_profiles: HashMap<String, String> = crash_best.into_iter().map(|(k, (_, p))| (k, p)).collect();

    DeckSnapshot {
        live: true,
        installed,
        versions,
        copies,
        tracked,
        built,
        targets,
        engines,
        godot_copies,
        godot_found,
        crash_profiles,
        self_exe: std::env::current_exe().ok(),
        self_pid: std::process::id(),
        recent_runs,
    }
}

/// Снимок движка одного проекта с диска — те же файлы, что читает egui (`engines::read`):
/// Godot — `project.godot` и `export_presets.cfg`, Unity — `ProjectVersion.txt` и lockfile.
fn engine_state(dir: &Path, kind: Kind) -> ds::EngineState {
    match kind {
        Kind::Godot => {
            let project = std::fs::read_to_string(dir.join("project.godot")).unwrap_or_default();
            let presets = std::fs::read_to_string(dir.join("export_presets.cfg")).unwrap_or_default();
            let export = windows_export_path(&presets).map(|p| dir.join(p));
            let exported_at = export.as_deref().and_then(modified);
            ds::EngineState {
                present: true,
                export,
                exported_at,
                version: anvil_core::source::godot_version(&project).unwrap_or_default(),
                open: false,
                editor: false,
            }
        }
        Kind::Unity => {
            let text =
                std::fs::read_to_string(dir.join("ProjectSettings").join("ProjectVersion.txt")).unwrap_or_default();
            let version = anvil_core::source::unity_version(&text).unwrap_or_default();
            ds::EngineState {
                present: true,
                export: None,
                exported_at: None,
                version: version.clone(),
                open: dir.join("Temp").join("UnityLockfile").exists(),
                editor: !version.is_empty() && unity_editor(&version).is_some(),
            }
        }
        Kind::Rust | Kind::Git => ds::EngineState::default(),
    }
}

/// `export_path` первого пресета под Windows (`platform="Windows Desktop"`), путь относительно проекта.
fn windows_export_path(presets: &str) -> Option<String> {
    let mut windows = false;
    for line in presets.lines().map(str::trim) {
        if line.starts_with("[preset.") && !line.contains(".options") {
            windows = false;
        } else if let Some(platform) = line.strip_prefix("platform=") {
            windows = platform.trim_matches('"') == "Windows Desktop";
        } else if windows && let Some(path) = line.strip_prefix("export_path=") {
            let path = path.trim_matches('"').trim_start_matches("res://");
            return (!path.is_empty()).then(|| path.replace('/', std::path::MAIN_SEPARATOR_STR));
        }
    }
    None
}

fn modified(path: &Path) -> Option<i64> {
    let time = std::fs::metadata(path).ok()?.modified().ok()?;
    time.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs() as i64)
}

/// Редактор Unity нужной версии: папка Unity Hub по умолчанию или та, что задана в Hub.
fn unity_editor(version: &str) -> Option<PathBuf> {
    unity_roots().into_iter().map(|root| root.join(version).join("Editor").join("Unity.exe")).find(|exe| exe.is_file())
}

fn unity_roots() -> Vec<PathBuf> {
    let mut roots = vec![PathBuf::from(r"C:\Program Files\Unity\Hub\Editor")];
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let file = PathBuf::from(appdata).join("UnityHub").join("secondaryInstallPath.json");
        if let Ok(text) = std::fs::read_to_string(file) {
            let path = text.trim().trim_matches('"').replace("\\\\", "\\");
            if !path.is_empty() {
                roots.insert(0, PathBuf::from(path));
            }
        }
    }
    roots
}

/// Редактор Godot: путь из настроек (`godot = "…"`), иначе первый `godot*.exe` в `PATH`.
fn godot_editor_found(configured: Option<&Path>) -> bool {
    if let Some(path) = configured {
        return path.is_file();
    }
    let Some(paths) = std::env::var_os("PATH") else { return false };
    std::env::split_paths(&paths).any(|dir| {
        let Ok(entries) = std::fs::read_dir(dir) else { return false };
        entries.flatten().map(|e| e.path()).any(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            name.starts_with("godot") && name.ends_with(".exe") && !name.contains("console")
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::runs::{End, Run};

    fn run(id: u64, key: &str, started: i64, ended: Option<i64>, code: Option<u32>, end: End, seen: bool) -> Run {
        Run {
            id,
            key: key.into(),
            name: "Demo".into(),
            profile: "test".into(),
            source: "сборка abc".into(),
            pid: 100 + id as u32,
            started,
            ended,
            code,
            end,
            log: None,
            service: false,
            from_code: true,
            seen,
            stopping: false,
        }
    }

    #[test]
    fn empty_items_still_map_history_and_crash() {
        let runs = vec![
            run(1, "gone|old", 100, Some(160), Some(101), End::Crashed, false),
            run(2, "gone|old", 200, Some(300), Some(0), End::Closed, true),
            run(3, "gone|new", 400, None, None, End::Running, true),
        ];
        let snap = snapshot(&Config::default(), &[], &runs);
        assert!(snap.live);
        assert_eq!(snap.tracked.len(), 3);
        assert!(snap.tracked[2].running && !snap.tracked[1].running);
        assert_eq!(snap.recent_runs.len(), 3);
        assert_eq!(snap.recent_runs[0].end, ds::RecentEnd::Crashed);
        assert_eq!(snap.recent_runs[0].code_text.as_deref(), Some("101 (паника Rust)"));
        assert_eq!(snap.recent_runs[2].end, ds::RecentEnd::Running);
        // Поздний закрывшийся запуск не стирает невиденное падение раньше — бейдж как в egui.
        assert_eq!(snap.crash_profiles.get("gone|old").map(String::as_str), Some("test"));
        assert_eq!(snap.self_pid, std::process::id());
        assert!(snap.copies.is_empty() && snap.installed.is_empty() && snap.engines.is_empty());
    }

    #[test]
    fn godot_export_path_and_engine_files() {
        let presets = "[preset.0]\n\nname=\"Web\"\nplatform=\"Web\"\nexport_path=\"web/index.html\"\n\n\
             [preset.0.options]\n\n[preset.1]\n\nname=\"Windows Desktop\"\nplatform=\"Windows Desktop\"\n\
             export_path=\"build/Demo.exe\"\n";
        assert!(windows_export_path(presets).is_some_and(|p| p.ends_with("Demo.exe")));
        assert_eq!(windows_export_path("[preset.0]\nplatform=\"Web\"\nexport_path=\"a.html\"\n"), None);

        let dir = std::env::temp_dir().join(format!("anvil-live-engines-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("build")).unwrap();
        std::fs::write(dir.join("project.godot"), "config/features=PackedStringArray(\"4.7\", \"Forward Plus\")\n")
            .unwrap();
        std::fs::write(dir.join("export_presets.cfg"), presets).unwrap();
        std::fs::write(dir.join("build").join("Demo.exe"), b"x").unwrap();
        let godot = engine_state(&dir, Kind::Godot);
        assert!(godot.present);
        assert_eq!(godot.version, "4.7");
        assert!(godot.exported_at.is_some());
        let exported_name = godot
            .export
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        assert_eq!(exported_name.as_deref(), Some("Demo.exe"));

        std::fs::create_dir_all(dir.join("ProjectSettings")).unwrap();
        std::fs::create_dir_all(dir.join("Temp")).unwrap();
        std::fs::write(dir.join("ProjectSettings").join("ProjectVersion.txt"), "m_EditorVersion: 2021.3.45f2\n")
            .unwrap();
        std::fs::write(dir.join("Temp").join("UnityLockfile"), b"").unwrap();
        let unity = engine_state(&dir, Kind::Unity);
        assert_eq!(unity.version, "2021.3.45f2");
        assert!(unity.open);
        std::fs::remove_dir_all(&dir).ok();
    }
}
