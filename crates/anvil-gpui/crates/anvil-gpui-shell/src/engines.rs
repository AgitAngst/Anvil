//! Движки GPUI (приёмка 10.9 `migrate-anvil-desktop`): экспорт Godot из кода,
//! запуск из исходников, открытие редакторов Godot/Unity и выбор редактора
//! Godot — по сценариям egui (`crates/anvil/src/app.rs`: `launch_item`,
//! `export_game`, `play_from_source`, `open_editor`; `engines.rs`: поиск
//! редакторов). Здесь — сборка команд и запуск поверх ядра (`anvil_core::runs`);
//! общий запуск Пульта (`runtime.rs`) не тронут: вызовы из `activity.rs`,
//! `actions.rs` и `program.rs` для Godot/Unity идут через этот модуль
//! (`engine_run_item`), остальное делегируется прежнему `run_item`.
//!
//! Всё рабочее — только при `can_edit()`: в демо и read-only ни экспорта, ни
//! запуска редактора, ни записи пути Godot. Планы команд — чистые функции
//! (редактор/экспорт/версия подаются готовыми), поэтому сборку команд и
//! отсутствие движков проверяют тесты на вымышленных данных, без запуска
//! настоящих движков. Экспорт идёт фоновой задачей оболочки (не Кузницы:
//! `forge_jobs`/`forge_project` этот кусок не касаются) и после успеха
//! запускает игру с меткой «экспорт <дата>», как egui-`After::LaunchExe`.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anvil_core::config::Output;
use anvil_core::deck::{Item, Kind, ProjectInput};
use anvil_core::runs;

use super::{Context, Instant, ShellView, Tone};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Готовая команда запуска движка: exe, аргументы, рабочая папка.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct EngineCommand {
    pub(super) exe: PathBuf,
    pub(super) args: Vec<String>,
    pub(super) dir: PathBuf,
}

/// Почему движковую операцию нельзя выполнить; тексты — как тосты egui.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum EngineError {
    /// Рабочий режим выключен (`can_edit()` ложен): ничего не запускаем и не пишем.
    ReadOnly,
    /// Редактор Godot не найден (ни заданный путь, ни PATH).
    GodotNotFound,
    /// В `export_presets.cfg` нет пресета «Windows Desktop».
    NoWindowsPreset,
    /// Игра уже запущена: экспорт не сможет перезаписать exe.
    GameRunning,
    /// Редактора Unity этой версии нет в Unity Hub (версия пуста — неизвестна).
    UnityNotFound(String),
}

impl EngineError {
    pub(super) fn message(&self) -> String {
        match self {
            EngineError::ReadOnly => t("данные только для чтения: запуск и сохранение отключены").to_owned(),
            EngineError::GodotNotFound => t("Godot не найден: укажите путь к редактору в меню строки").to_owned(),
            EngineError::NoWindowsPreset => t("В export_presets.cfg нет пресета «Windows Desktop»").to_owned(),
            EngineError::GameRunning => t("игра запущена — закройте её, чтобы экспортировать").to_owned(),
            EngineError::UnityNotFound(version) if version.is_empty() => {
                format!("Unity {}", t("не найден в Unity Hub"))
            }
            EngineError::UnityNotFound(version) => format!("Unity {version} {}", t("не найден в Unity Hub")),
        }
    }
}

fn path_arg(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// План экспорта Godot под Windows и игры после него — как egui-`export_game`:
/// проверить пресет, редактор и что игра не запущена; папка сборки —
/// родительская для экспортируемого exe (её создаёт вызывающий).
/// Аргументы дословно: `--headless --path <проект> --export-release
/// "Windows Desktop" <экспорт>`.
pub(super) fn plan_godot_export(
    editable: bool,
    editor: Option<&Path>,
    export: Option<&Path>,
    project: &Path,
    game_running: bool,
) -> Result<EngineCommand, EngineError> {
    if !editable {
        return Err(EngineError::ReadOnly);
    }
    let Some(export) = export.filter(|p| !p.as_os_str().is_empty()) else {
        return Err(EngineError::NoWindowsPreset);
    };
    let Some(editor) = editor else {
        return Err(EngineError::GodotNotFound);
    };
    if game_running {
        return Err(EngineError::GameRunning);
    }
    Ok(EngineCommand {
        exe: editor.to_path_buf(),
        args: vec![
            "--headless".to_owned(),
            "--path".to_owned(),
            path_arg(project),
            "--export-release".to_owned(),
            "Windows Desktop".to_owned(),
            path_arg(export),
        ],
        dir: project.to_path_buf(),
    })
}

/// План игры из исходников — как egui-`play_from_source`: `<godot> --path <проект>`.
pub(super) fn plan_godot_play_source(
    editable: bool,
    editor: Option<&Path>,
    project: &Path,
) -> Result<EngineCommand, EngineError> {
    if !editable {
        return Err(EngineError::ReadOnly);
    }
    let Some(editor) = editor else {
        return Err(EngineError::GodotNotFound);
    };
    Ok(EngineCommand {
        exe: editor.to_path_buf(),
        args: vec!["--path".to_owned(), path_arg(project)],
        dir: project.to_path_buf(),
    })
}

/// План открытия проекта в редакторе Godot — как egui-`open_editor`:
/// `<godot> -e --path <проект>`.
pub(super) fn plan_godot_open_editor(
    editable: bool,
    editor: Option<&Path>,
    project: &Path,
) -> Result<EngineCommand, EngineError> {
    if !editable {
        return Err(EngineError::ReadOnly);
    }
    let Some(editor) = editor else {
        return Err(EngineError::GodotNotFound);
    };
    Ok(EngineCommand {
        exe: editor.to_path_buf(),
        args: vec!["-e".to_owned(), "--path".to_owned(), path_arg(project)],
        dir: project.to_path_buf(),
    })
}

/// План открытия проекта Unity в редакторе его версии — как egui-`open_editor`:
/// `<Unity.exe> -projectPath <проект>`. Редактор ищется по версии проекта
/// (`ProjectVersion.txt`); нет его — честная ошибка с версией.
pub(super) fn plan_unity_open(
    editable: bool,
    editor: Option<&Path>,
    version: &str,
    project: &Path,
) -> Result<EngineCommand, EngineError> {
    if !editable {
        return Err(EngineError::ReadOnly);
    }
    let Some(editor) = editor else {
        return Err(EngineError::UnityNotFound(version.to_owned()));
    };
    Ok(EngineCommand {
        exe: editor.to_path_buf(),
        args: vec!["-projectPath".to_owned(), path_arg(project)],
        dir: project.to_path_buf(),
    })
}

/// Выбор редактора Godot — правило egui-`engines::godot_editor`: заданный в
/// настройках путь действует, только если файл есть (запасного PATH при битом
/// заданном пути нет); без заданного — находка из PATH.
pub(super) fn resolve_godot_editor(
    configured: Option<&Path>,
    configured_exists: bool,
    path_hit: Option<&Path>,
) -> Option<PathBuf> {
    match configured {
        Some(path) => configured_exists.then(|| path.to_path_buf()),
        None => path_hit.map(Path::to_path_buf),
    }
}

/// Первый `godot*.exe` (не консольный) в папках PATH — как egui; проверка
/// папок подаётся списком, чтобы тест гонял вымышленные каталоги.
pub(super) fn godot_editor_in_path(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().filter(|dir| dir.is_absolute()).find_map(|dir| {
        let entries = std::fs::read_dir(dir).ok()?;
        entries.flatten().map(|e| e.path()).find(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            name.starts_with("godot") && name.ends_with(".exe") && !name.contains("console") && p.is_file()
        })
    })
}

/// Редактор Godot сейчас: заданный путь из настроек, иначе PATH (разбор PATH
/// один вызов на действие, не на кадр).
pub(super) fn godot_editor_path(configured: Option<&Path>) -> Option<PathBuf> {
    // Находку в PATH ищем только без заданного пути: с заданным битым путём
    // egui не подхватывает PATH — `resolve_godot_editor` это держит.
    if let Some(path) = configured {
        return resolve_godot_editor(configured, path.is_file(), None);
    }
    let dirs: Vec<PathBuf> =
        std::env::var_os("PATH").map(|paths| std::env::split_paths(&paths).collect()).unwrap_or_default();
    let hit = godot_editor_in_path(&dirs);
    resolve_godot_editor(None, false, hit.as_deref())
}

/// Версия редактора Godot по имени файла: `Godot_v4.7.1-stable_win64.exe` → `4.7.1`
/// (как egui-`engines::godot_editor_version`; пусто — не разобрать).
pub(super) fn godot_editor_version(exe: &Path) -> Option<String> {
    let name = exe.file_name()?.to_string_lossy().to_lowercase();
    let rest = name.split("_v").nth(1)?;
    let version: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    (!version.is_empty()).then_some(version)
}

/// `export_path` первого пресета под Windows (`platform="Windows Desktop"`),
/// путь относительно проекта. Общее чтение для запуска и снимка Пульта.
pub(super) fn windows_export_path(presets: &str) -> Option<String> {
    let mut windows = false;
    for line in presets.lines().map(str::trim) {
        if line.starts_with("[preset.") && !line.contains(".options") {
            windows = false;
        } else if let Some(platform) = line.strip_prefix("platform=") {
            windows = platform.trim_matches('"') == "Windows Desktop";
        } else if windows && let Some(path) = line.strip_prefix("export_path=") {
            let path = path.trim_matches('"').trim_start_matches("res://");
            let path = path.replace('/', std::path::MAIN_SEPARATOR_STR);
            let target = Path::new(&path);
            if !target.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                || path.contains(':')
                || path.split(['/', '\\']).any(|s| s == "..")
                || target
                    .components()
                    .any(|part| !matches!(part, std::path::Component::Normal(_) | std::path::Component::CurDir))
            {
                return None;
            }
            return Some(path);
        }
    }
    None
}

/// Экспортируемый exe проекта Godot по его `export_presets.cfg` с диска.
pub(super) fn godot_export_in_project(project: &Path) -> Option<PathBuf> {
    let presets = std::fs::read_to_string(project.join("export_presets.cfg")).ok()?;
    windows_export_path(&presets).map(|p| project.join(p))
}

/// Кандидат в редактор Unity одной версии в одном корне Hub.
pub(super) fn unity_editor_candidate(root: &Path, version: &str) -> PathBuf {
    root.join(version).join("Editor").join("Unity.exe")
}

/// Редактор Unity нужной версии по корням Hub; `exists` подаётся вызывающим
/// (настоящий вызов — `is_file`, тест — вымышленный предикат). Пустая версия —
/// редактора нет честно, а не кандидат «<корень>/Editor/Unity.exe».
pub(super) fn resolve_unity_editor(
    version: &str,
    roots: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if version.is_empty()
        || !version.starts_with(|c: char| c.is_ascii_digit())
        || !version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
    {
        return None;
    }
    roots.iter().map(|root| unity_editor_candidate(root, version)).find(|exe| exists(exe))
}

/// Установленные через Unity Hub версии редакторов по заданным корням:
/// сортировка и дедуп — как egui-`unity_editors`. Пустые корни — пустой список
/// (движков нет — честно, без выдуманных версий).
pub(super) fn unity_editors_in_roots(roots: &[PathBuf]) -> Vec<String> {
    let mut versions: Vec<String> = roots
        .iter()
        .filter_map(|root| std::fs::read_dir(root).ok())
        .flatten()
        .flatten()
        .filter(|e| e.path().join("Editor").join("Unity.exe").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    versions.sort();
    versions.dedup();
    versions
}

/// Папки, куда Unity Hub ставит редакторы (как egui/live: корень по умолчанию
/// и заданная в Hub папка из `%APPDATA%\UnityHub\secondaryInstallPath.json`).
pub(super) fn unity_roots() -> Vec<PathBuf> {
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

/// Редактор Unity нужной версии с диска (корни Hub, файл должен быть).
pub(super) fn unity_editor(version: &str) -> Option<PathBuf> {
    resolve_unity_editor(version, &unity_roots(), |exe| exe.is_file())
}

impl ShellView {
    /// Запуск предмета движка; для Rust/Git — прежний `run_item` без изменений.
    /// Godot: из кода — экспорт и игра; иначе — экспортный exe, а нет его —
    /// из исходников (находка редактора здесь с PATH, шире `runtime.rs`, который
    /// смотрит только заданный путь). Unity: открыть в своей версии редактора.
    pub(super) fn engine_run_item(&mut self, index: usize, from_code: bool, separate: bool, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(item) = self.items.get(index).cloned() else { return };
        match item.kind {
            Kind::Godot => {
                if self.launch_guard.launching(&item.key, Instant::now()) {
                    return;
                }
                let started = if from_code {
                    self.engine_export_and_play(&item, cx)
                } else if self.engine_godot_export_file(&item).is_some() {
                    // Общий запуск сам записывает время, только если процесс стартовал.
                    self.run_item(index, false, separate, cx);
                    return;
                } else {
                    self.engine_play_from_source_item(&item, cx)
                };
                if started {
                    self.engine_mark_launched(&item, cx);
                    self.refresh_live(cx);
                }
            }
            Kind::Unity => {
                if self.launch_guard.launching(&item.key, Instant::now()) {
                    return;
                }
                if self.engine_open_editor_item(&item, cx) {
                    self.engine_mark_launched(&item, cx);
                    self.refresh_live(cx);
                }
            }
            Kind::Rust | Kind::Git => self.run_item(index, from_code, separate, cx),
        }
    }

    /// Открыть предмет в редакторе движка (меню строки и страница): Godot —
    /// `-e --path`, Unity — `-projectPath` в версии из проекта.
    pub(super) fn open_engine_editor(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(item) = self.items.get(index).cloned() else { return };
        if self.launch_guard.launching(&item.key, Instant::now()) {
            return;
        }
        if self.engine_open_editor_item(&item, cx) {
            self.engine_mark_launched(&item, cx);
            self.refresh_live(cx);
        }
    }

    /// Играть из исходников (явный пункт меню/страницы, в отличие от главного
    /// запуска Godot, который предпочитает экспортный exe).
    pub(super) fn engine_play_from_source(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(item) = self.items.get(index).cloned() else { return };
        if self.launch_guard.launching(&item.key, Instant::now()) {
            return;
        }
        if self.engine_play_from_source_item(&item, cx) {
            self.engine_mark_launched(&item, cx);
            self.refresh_live(cx);
        }
    }

    /// Экспортный exe проекта, если файл на месте: путь — из снимка движков
    /// или напрямую из `export_presets.cfg` (снимок может отставать).
    fn engine_godot_export_file(&self, item: &Item) -> Option<PathBuf> {
        let from_snapshot =
            self.snapshot.engines.get(&item.project).and_then(|state| state.export.clone()).filter(|exe| exe.is_file());
        from_snapshot.or_else(|| godot_export_in_project(&item.project).filter(|exe| exe.is_file()))
    }

    /// Запущена ли игра этого предмета (экспортный exe в снимке процессов —
    /// кандидаты `godot_copies` уже отфильтрованы по стволу имени).
    fn engine_game_running(&self, item: &Item) -> bool {
        let Some(export) = godot_export_in_project(&item.project)
            .or_else(|| self.snapshot.engines.get(&item.project).and_then(|s| s.export.clone()))
        else {
            return false;
        };
        self.snapshot
            .godot_copies
            .iter()
            .any(|copy| copy.path.as_deref().is_some_and(|p| anvil_core::source::same_dir(p, &export)))
            || self
                .runs
                .iter()
                .rev()
                .any(|run| run.key == item.key && run.running() && run.source.starts_with("экспорт"))
    }

    /// Открыть в редакторе по предмету; план и ошибка — чистыми функциями выше.
    fn engine_open_editor_item(&mut self, item: &Item, cx: &mut Context<Self>) -> bool {
        let plan = match item.kind {
            Kind::Godot => {
                let editor = godot_editor_path(self.config.godot.as_deref());
                plan_godot_open_editor(self.can_edit(), editor.as_deref(), &item.project)
            }
            Kind::Unity => {
                let input = self.inputs.iter().find(|i| i.path == item.project);
                let version = self.engine_unity_version(&item.project, input);
                let editor = unity_editor(&version);
                plan_unity_open(self.can_edit(), editor.as_deref(), &version, &item.project)
            }
            _ => return false,
        };
        match plan {
            Ok(command) => self.engine_start(&item.name, &command, None, cx),
            Err(error) => {
                self.push_toast(error.message(), Tone::Warning, cx);
                false
            }
        }
    }

    /// Играть из исходников по предмету.
    fn engine_play_from_source_item(&mut self, item: &Item, cx: &mut Context<Self>) -> bool {
        if item.kind != Kind::Godot {
            return false;
        }
        let editor = godot_editor_path(self.config.godot.as_deref());
        let tag = self.engine_game_tag(item, "исходники".to_owned());
        match plan_godot_play_source(self.can_edit(), editor.as_deref(), &item.project) {
            Ok(command) => self.engine_start(&item.name, &command, Some(tag), cx),
            Err(error) => {
                self.push_toast(error.message(), Tone::Warning, cx);
                false
            }
        }
    }

    /// Экспорт и игра по предмету: фоновая задача оболочки (не Кузницы) —
    /// команда плана, затем запуск собранной игры. `true` — задача встала;
    /// выбор сделан, как у egui-`export_game` с `play = true`.
    fn engine_export_and_play(&mut self, item: &Item, cx: &mut Context<Self>) -> bool {
        let task_key = format!("godot-export:{}", item.key);
        if self.runtime_tasks.contains_key(&task_key) {
            self.push_toast(t("Экспорт этого предмета уже идёт").to_owned(), Tone::Neutral, cx);
            return false;
        }
        let editor = godot_editor_path(self.config.godot.as_deref());
        let export = godot_export_in_project(&item.project);
        let plan = plan_godot_export(
            self.can_edit(),
            editor.as_deref(),
            export.as_deref(),
            &item.project,
            self.engine_game_running(item),
        );
        let command = match plan {
            Ok(command) => command,
            Err(error) => {
                let text = if matches!(error, EngineError::GameRunning) {
                    format!("{}: {}", item.name, error.message())
                } else {
                    error.message()
                };
                self.push_toast(text, Tone::Warning, cx);
                return false;
            }
        };
        let export = export.expect("план экспорта без пути не строится");
        if let Some(dir) = export.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tag = self.engine_game_tag(item, format!("экспорт {}", anvil_core::i18n::date(anvil_core::i18n::now())));
        let job_name = item.name.clone();
        let job_project = item.project.clone();
        let bg = cx
            .background_executor()
            .spawn(async move { engine_export_and_play(job_name, job_project, command, export, tag) });
        let done_key = task_key.clone();
        self.runtime_tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.runtime_tasks.remove(&done_key);
                    if let Err(error) = result {
                        this.push_toast(error, Tone::Danger, cx);
                    }
                    this.refresh_live(cx);
                });
            }),
        );
        true
    }

    /// Метка запуска игры — как egui-`game_tag`: журнал только при «Писать вывод: Всё».
    fn engine_game_tag(&self, item: &Item, source: String) -> runs::Tag {
        runs::Tag {
            key: item.key.clone(),
            name: item.name.clone(),
            profile: String::new(),
            source,
            log: self.config.runs.output == Output::All,
            service: false,
            from_code: false,
        }
    }

    /// Запустить команду движка через системный слой; ошибку — в уведомление.
    fn engine_start(
        &mut self,
        name: &str,
        command: &EngineCommand,
        tag: Option<runs::Tag>,
        cx: &mut Context<Self>,
    ) -> bool {
        let dir = if command.dir.as_os_str().is_empty() {
            command.exe.parent().map(Path::to_path_buf).unwrap_or_default()
        } else {
            command.dir.clone()
        };
        let spec = runs::Launch { exe: command.exe.clone(), args: command.args.clone(), dir, env: Vec::new(), tag };
        match runs::start(&spec) {
            Ok(_) => true,
            Err(error) => {
                self.push_toast(format!("{name}: {error}"), Tone::Danger, cx);
                false
            }
        }
    }

    /// Версия Unity проекта: снимок движков, иначе вход Пульта, иначе файл проекта.
    pub(super) fn engine_unity_version(&self, project: &Path, input: Option<&ProjectInput>) -> String {
        if let Some(state) = self.snapshot.engines.get(project)
            && !state.version.is_empty()
        {
            return state.version.clone();
        }
        if let Some(version) = input.and_then(|i| i.engine_version.clone()).flatten() {
            return version;
        }
        let text =
            std::fs::read_to_string(project.join("ProjectSettings").join("ProjectVersion.txt")).unwrap_or_default();
        anvil_core::source::unity_version(&text).unwrap_or_default()
    }

    /// Редакторы Unity из Hub для вкладки «Движки» (как egui-список в настройках).
    pub(super) fn engine_unity_editors(&self) -> Vec<String> {
        unity_editors_in_roots(&unity_roots())
    }

    /// Запомнить запуск движка: гард, время сортировки Пульта, запись настроек
    /// (та же тройка, что `runtime_mark_launched` у общего запуска).
    fn engine_mark_launched(&mut self, item: &Item, cx: &mut Context<Self>) {
        self.launch_guard.begin(&item.key, Instant::now());
        self.config.deck.launched.insert(item.key.clone(), anvil_core::i18n::now());
        self.save_settings(cx);
    }

    /// «Выбрать…» редактора Godot: системный выбор файла, путь — в конфиг с
    /// откатом при отказе записи; вне рабочего режима диалог не открывается.
    pub(super) fn choose_godot_editor(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("Редактор Godot").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if !this.can_edit() {
                    return;
                }
                let backup = this.config.godot.clone();
                this.config.godot = Some(path);
                if this.save_settings(cx) {
                    this.refresh_live(cx);
                } else {
                    this.config.godot = backup;
                }
            });
        })
        .detach();
    }

    /// «Искать в PATH»: забыть заданный путь Godot (как egui-`reset_godot`),
    /// с откатом при отказе записи.
    pub(super) fn reset_godot_editor(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.config.godot.is_none() {
            return;
        }
        let backup = self.config.godot.clone();
        self.config.godot = None;
        if self.save_settings(cx) {
            self.refresh_live(cx);
        } else {
            self.config.godot = backup;
        }
    }
}

/// Фон: экспорт Godot командой плана и запуск собранной игры; ошибка —
/// строкой для тоста (последняя непустая строка stderr, как у сборки Пульта).
fn engine_export_and_play(
    name: String,
    project: PathBuf,
    command: EngineCommand,
    export: PathBuf,
    tag: runs::Tag,
) -> Result<u32, String> {
    let failed = |detail: String| format!("{}: {name}: {detail}", t("Экспорт не удался"));
    let mut cmd = Command::new(&command.exe);
    cmd.args(&command.args).current_dir(&project).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim).unwrap_or_default();
        let line =
            if line.chars().count() > 200 { line.chars().take(200).collect::<String>() } else { line.to_owned() };
        return Err(failed(line));
    }
    if !export.is_file() {
        return Err(failed(export.display().to_string()));
    }
    let spec = runs::Launch { exe: export, args: Vec::new(), dir: project, env: Vec::new(), tag: Some(tag) };
    runs::start(&spec).map_err(|error| format!("{name}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj() -> PathBuf {
        PathBuf::from(r"E:\demo\Lantern")
    }

    fn editor() -> PathBuf {
        PathBuf::from(r"E:\tools\Godot_v4.7.1-stable_win64.exe")
    }

    fn export_exe() -> PathBuf {
        proj().join(r"build\Lantern.exe")
    }

    #[test]
    fn godot_export_command_assembly() {
        let cmd = plan_godot_export(true, Some(&editor()), Some(&export_exe()), &proj(), false).unwrap();
        assert_eq!(cmd.exe, editor());
        assert_eq!(
            cmd.args,
            vec![
                "--headless",
                "--path",
                r"E:\demo\Lantern",
                "--export-release",
                "Windows Desktop",
                r"E:\demo\Lantern\build\Lantern.exe",
            ]
        );
        assert_eq!(cmd.dir, proj());
    }

    #[test]
    fn godot_play_source_and_open_editor_commands() {
        let play = plan_godot_play_source(true, Some(&editor()), &proj()).unwrap();
        assert_eq!(play.args, vec!["--path", r"E:\demo\Lantern"]);
        let open = plan_godot_open_editor(true, Some(&editor()), &proj()).unwrap();
        assert_eq!(open.args, vec!["-e", "--path", r"E:\demo\Lantern"]);
        assert_eq!(open.exe, editor());
    }

    #[test]
    fn unity_open_command_assembly() {
        let unity = PathBuf::from(r"C:\Program Files\Unity\Hub\Editor\2021.3.45f2\Editor\Unity.exe");
        let cmd = plan_unity_open(true, Some(&unity), "2021.3.45f2", &proj()).unwrap();
        assert_eq!(cmd.exe, unity);
        assert_eq!(cmd.args, vec!["-projectPath", r"E:\demo\Lantern"]);
    }

    #[test]
    fn read_only_blocks_every_engine_plan() {
        // can_edit() ложен — отказ до проверки движков, даже когда всё есть.
        assert_eq!(
            plan_godot_export(false, Some(&editor()), Some(&export_exe()), &proj(), false),
            Err(EngineError::ReadOnly)
        );
        assert_eq!(plan_godot_play_source(false, Some(&editor()), &proj()), Err(EngineError::ReadOnly));
        assert_eq!(plan_godot_open_editor(false, Some(&editor()), &proj()), Err(EngineError::ReadOnly));
        assert_eq!(plan_unity_open(false, Some(&editor()), "2021.3.45f2", &proj()), Err(EngineError::ReadOnly));
        assert_eq!(EngineError::ReadOnly.message(), t("данные только для чтения: запуск и сохранение отключены"));
    }

    #[test]
    fn missing_godot_and_preset_are_errors_in_egui_order() {
        // Нет пресета — раньше проверки редактора (как egui-`export_game`).
        assert_eq!(plan_godot_export(true, None, None, &proj(), false), Err(EngineError::NoWindowsPreset));
        assert_eq!(plan_godot_export(true, None, Some(&export_exe()), &proj(), false), Err(EngineError::GodotNotFound));
        assert_eq!(plan_godot_play_source(true, None, &proj()), Err(EngineError::GodotNotFound));
        assert_eq!(plan_godot_open_editor(true, None, &proj()), Err(EngineError::GodotNotFound));
        // Запущенная игра блокирует именно экспорт, а не игру из исходников.
        assert_eq!(
            plan_godot_export(true, Some(&editor()), Some(&export_exe()), &proj(), true),
            Err(EngineError::GameRunning)
        );
        assert!(plan_godot_play_source(true, Some(&editor()), &proj()).is_ok());
    }

    #[test]
    fn configured_godot_without_file_does_not_fall_back_to_path() {
        let configured = PathBuf::from(r"E:\gone\Godot.exe");
        let in_path = editor();
        assert_eq!(resolve_godot_editor(Some(&configured), false, Some(&in_path)), None);
        assert_eq!(resolve_godot_editor(Some(&configured), true, Some(&in_path)), Some(configured.clone()));
        assert_eq!(resolve_godot_editor(None, false, Some(&in_path)), Some(in_path));
        assert_eq!(resolve_godot_editor(None, false, None), None);
    }

    #[test]
    fn godot_in_path_skips_console_and_empty_dirs() {
        let base = std::env::temp_dir().join(format!("anvil-accept-engines-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let first = base.join("first");
        let second = base.join("second");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        std::fs::write(first.join("godot_console.exe"), b"x").unwrap();
        std::fs::write(second.join("Godot_v4.7.1-stable_win64.exe"), b"x").unwrap();
        let dirs = vec![first.clone(), second.clone()];
        assert_eq!(godot_editor_in_path(&dirs), Some(second.join("Godot_v4.7.1-stable_win64.exe")));
        assert_eq!(godot_editor_in_path(&[]), None);
        assert_eq!(godot_editor_in_path(&[base.join("нет-такой")]), None);
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn windows_preset_parsing_on_fictitious_text() {
        let presets = "[preset.0]\n\nname=\"Web\"\nplatform=\"Web\"\nexport_path=\"web/index.html\"\n\n\
             [preset.0.options]\n\n[preset.1]\n\nname=\"Windows Desktop\"\nplatform=\"Windows Desktop\"\n\
             export_path=\"build/Demo.exe\"\n";
        let path = windows_export_path(presets).unwrap();
        assert!(path.starts_with("build") && path.ends_with("Demo.exe"));
        assert_eq!(windows_export_path("[preset.0]\nplatform=\"Web\"\nexport_path=\"a.html\"\n"), None);
        assert_eq!(windows_export_path(""), None);
        for bad in ["../other.exe", "res://../outside.exe", "C:/outside.exe", "file.txt"] {
            assert_eq!(
                windows_export_path(&format!("[preset.0]\nplatform=\"Windows Desktop\"\nexport_path=\"{bad}\"")),
                None
            );
        }
        // res:// снимается, пустой путь пресетом не считается.
        assert_eq!(
            windows_export_path("[preset.0]\nplatform=\"Windows Desktop\"\nexport_path=\"res://g.exe\"\n").as_deref(),
            Some("g.exe")
        );
        assert_eq!(windows_export_path("[preset.0]\nplatform=\"Windows Desktop\"\nexport_path=\"\"\n"), None);
    }

    #[test]
    fn godot_editor_version_from_filename() {
        assert_eq!(godot_editor_version(Path::new("Godot_v4.7.1-stable_win64.exe")).as_deref(), Some("4.7.1"));
        assert_eq!(
            godot_editor_version(Path::new(r"E:\tools\Godot_v4.5-beta2_mono_win64.exe")).as_deref(),
            Some("4.5")
        );
        assert_eq!(godot_editor_version(Path::new("godot.exe")), None);
    }

    #[test]
    fn unity_editor_resolution_and_missing_engine() {
        let roots = vec![PathBuf::from(r"C:\Hub"), PathBuf::from(r"D:\UnityEditor")];
        let existing = unity_editor_candidate(&roots[1], "2021.3.45f2");
        let found = resolve_unity_editor("2021.3.45f2", &roots, |p| p == existing);
        assert_eq!(found, Some(existing));
        // Движков нет: ни один кандидат не существует.
        assert_eq!(resolve_unity_editor("2021.3.45f2", &roots, |_| false), None);
        // Версия не прочиталась — кандидата нет, план честно говорит без версии.
        assert_eq!(resolve_unity_editor("", &roots, |_| true), None);
        assert_eq!(resolve_unity_editor("../Editor", &roots, |_| true), None);
        let err = plan_unity_open(true, None, "2021.3.45f2", &proj()).unwrap_err();
        assert_eq!(err, EngineError::UnityNotFound("2021.3.45f2".into()));
        assert!(err.message().contains("2021.3.45f2"));
        let err = plan_unity_open(true, None, "", &proj()).unwrap_err();
        assert!(!err.message().contains("  "), "пустая версия без двойного пробела: {}", err.message());
    }

    #[test]
    fn unity_editors_in_roots_on_fictitious_hub() {
        let base = std::env::temp_dir().join(format!("anvil-accept-hub-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("Editor");
        // Стоит только 2021.3.45f2; 2022.1.0 — папка без exe, не редактор.
        std::fs::create_dir_all(root.join("2021.3.45f2").join("Editor")).unwrap();
        std::fs::write(root.join("2021.3.45f2").join("Editor").join("Unity.exe"), b"x").unwrap();
        std::fs::create_dir_all(root.join("2022.1.0f1")).unwrap();
        assert_eq!(unity_editors_in_roots(std::slice::from_ref(&root)), vec!["2021.3.45f2".to_owned()]);
        assert!(unity_editors_in_roots(&[]).is_empty());
        assert!(unity_editors_in_roots(&[base.join("нет-такой")]).is_empty());
        std::fs::remove_dir_all(&base).ok();
    }
}
