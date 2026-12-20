//! Экран выбранного проекта Кузницы (задача 7.3 OpenSpec
//! `migrate-anvil-desktop`): сводка по egui-карточке проекта
//! (`crates/anvil/src/ui/project.rs`) и вкладка зависимостей по
//! `crates/anvil/src/ui/deps.rs` в офлайн-виде ядра (`anvil_core::deps`).
//! Вкладки заданий, выпусков и источников рисуют соседние исполнители
//! (`forge_jobs`/`forge_release`/`forge_sources`), специализированную
//! карточку сводки — `forge_special`.
//!
//! Данные проекта читаются фоном один раз на выбранную папку
//! (`anvil_core::deps::read_project`: только чтение, без сети) и лежат в
//! [`State`] вместе с выбранной вкладкой: уход с экрана и возврат вкладку
//! не сбрасывают, смена проекта восстанавливает сохранённую, если она
//! видна для его вида. В демо чтение заменено вымышленными данными.
//! Рабочие операции (сборка, обновления, публикация) этот экран не делает —
//! они у соседних вкладок; здесь только чтение и перечитывание.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use anvil_core::deck::Kind;
use anvil_core::deps::{AdvisoryHit, Change, ProjectData, Report};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{TabOption, Tabs};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Card, CardTitle, Dot, FieldRow, Mono, Note, Spinner, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Task, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Вкладка экрана проекта. `Jobs`, `Release` и `Sources` наполняют соседние
/// исполнители; сводка и зависимости — этот файл.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Tab {
    #[default]
    Summary,
    Jobs,
    Release,
    Sources,
    Deps,
}

impl Tab {
    fn label(self) -> &'static str {
        match self {
            Tab::Summary => t("Сводка"),
            Tab::Jobs => t("Задания"),
            Tab::Release => t("Выпуски"),
            Tab::Sources => t("Источники"),
            Tab::Deps => t("Зависимости"),
        }
    }
}

/// Видимые вкладки: зависимости — только у Rust-проектов (как egui прячет
/// `Install`/`Deps` у остальных видов), остальные — у всех.
fn tabs_for(rust: bool) -> Vec<Tab> {
    let mut tabs = vec![Tab::Summary, Tab::Jobs, Tab::Release, Tab::Sources];
    if rust {
        tabs.push(Tab::Deps);
    }
    tabs
}

/// Восстановить выбранную вкладку для проекта: сохранённая, если видна,
/// иначе первая видимая (как egui берёт позицию 0 отфильтрованного списка).
fn restore_tab(saved: Tab, rust: bool) -> Tab {
    let tabs = tabs_for(rust);
    if tabs.contains(&saved) { saved } else { tabs[0] }
}

/// Ключ карты вкладок по проекту: путь папки в нижнем регистре, как ключи
/// настроек egui (`a|b` у предметов Пульта здесь не нужен — проект один).
fn tab_key(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// Вкладка конкретного проекта из карты памяти: своя у каждого проекта,
/// невидимая виду не показывается, но запомненная не стирается — проект
/// вернётся, и его вкладка восстановится.
fn effective_tab(tabs: &HashMap<String, Tab>, path: &Path, rust: bool) -> Tab {
    let saved = tabs.get(&tab_key(path)).copied().unwrap_or_default();
    restore_tab(saved, rust)
}

/// Запомнить выбранную вкладку за проектом (выбор на вкладках экрана).
fn remember_tab(tabs: &mut HashMap<String, Tab>, path: &Path, tab: Tab) {
    tabs.insert(tab_key(path), tab);
}

/// Подпись вкладки с числом внимания: изменения у источников, дубли версий
/// у зависимостей — как подписи egui-вкладок `Changes`/`Deps`.
fn tab_label(tab: Tab, rust: bool, changes: usize, attention: usize) -> String {
    let base = tab.label().to_owned();
    let count = match tab {
        Tab::Sources if changes > 0 => changes,
        Tab::Deps if rust => attention,
        _ => 0,
    };
    if count > 0 { format!("{base} · {count}") } else { base }
}

/// Нужно ли фоновое чтение: папка сменилась или данных ещё нет, и чтение
/// прямо сейчас не идёт (повторный кадр второй запрос не запускает).
fn needs_read(loaded: Option<&Path>, current: &Path, loading: bool) -> bool {
    !loading && !loaded.is_some_and(|path| anvil_core::source::same_dir(path, current))
}

/// Состояние экрана проекта: вкладки по проектам, прочитанные данные и
/// ручка фонового чтения. Живёт в `ShellView` между кадрами, поэтому вкладка
/// каждого проекта восстанавливается при возврате на экран и при смене
/// выбранного проекта туда-обратно.
#[derive(Default)]
pub(super) struct State {
    /// Выбранная вкладка по ключу папки проекта (`tab_key`).
    pub(super) tabs: HashMap<String, Tab>,
    /// Папка, для которой заказано/выполнено чтение.
    pub(super) path: Option<PathBuf>,
    /// Прочитанные данные этой папки, если чтение завершено.
    pub(super) data: Option<ProjectData>,
    /// Идёт фоновое чтение.
    pub(super) loading: bool,
    /// Идёт сетевая проверка зависимостей (только рабочий профиль).
    pub(super) checking: bool,
    /// Ручка фоновой задачи: замена отменяет предыдущую.
    pub(super) task: Option<Task<()>>,
    /// Ручки фокуса вкладок по числу видимых (Tab-остановки набора).
    pub(super) focus_tabs: Vec<FocusHandle>,
    /// Ручки фокуса кнопок экрана по ключу.
    pub(super) dyn_focus: HashMap<String, FocusHandle>,
}

/// Карточка раздела сводки/зависимостей: заголовок набора и тело столбцом.
fn project_card(palette: Palette, id: ElementId, name: String, icon: Icon, body: Div) -> Card {
    Card::at(palette, id, name.clone())
        .child(CardTitle::decorative(palette, icon, name))
        .child(div().h(px(sizes::GAP_Y)))
        .child(body)
}

/// Тело карточки одним столбцом с отступами между строками.
fn card_body() -> Div {
    div().flex().flex_col().gap(px(sizes::GAP_Y))
}

/// Вымышленные данные демо: те же выдуманные проекты, что у Пульта
/// (`E:\demo\lantern` и соседи), диск не трогаем.
fn demo_data(path: &Path) -> ProjectData {
    let now = anvil_core::i18n::now();
    let deps = Report {
        checked: now - 3_600,
        packages: [
            ("demoapp", "0.2.0", None),
            ("serde", "1.0.219", Some("registry+https://github.com/rust-lang/crates.io-index")),
            ("tokio", "1.40.0", Some("registry+https://github.com/rust-lang/crates.io-index")),
        ]
        .into_iter()
        .map(|(name, version, source)| anvil_core::deps::LockedPackage {
            name: name.to_owned(),
            version: version.to_owned(),
            source: source.map(str::to_owned),
        })
        .collect(),
        direct: BTreeMap::from([("serde".to_owned(), "1.0.219".to_owned()), ("tokio".to_owned(), "1.40.0".to_owned())]),
        duplicates: Vec::new(),
        kit: Some(anvil_core::deps::KitUse { tag: Some("kit-v0.3.0".to_owned()), commit: "0123456".to_owned() }),
        error: None,
        // Демо: сеть не трогаем и онлайн-поля не выдумываем.
        updates: Vec::new(),
        held: Vec::new(),
        advisories: Vec::new(),
        online_checked: false,
        rustsec_error: None,
    };
    ProjectData {
        meta: Ok(anvil_core::meta::Meta {
            version: Some("0.2.0".to_owned()),
            description: Some("Demo project for the GPUI shell.".to_owned()),
            repository: Some("https://github.com/example/demoapp".to_owned()),
            packages: 1,
            bins: vec![
                anvil_core::meta::Bin {
                    name: "demoapp-desktop".to_owned(),
                    package: "demoapp".to_owned(),
                    gui: true,
                    hint: Default::default(),
                },
                anvil_core::meta::Bin {
                    name: "demoapp-tool".to_owned(),
                    package: "demoapp".to_owned(),
                    gui: false,
                    hint: Default::default(),
                },
            ],
            target_dir: path.join("target"),
            releases_repo: None,
        }),
        git: Some(anvil_core::deps::GitSummary {
            branch: Some("main".to_owned()),
            changes: 3,
            last_tag: Some("v0.2.0".to_owned()),
            last_hash: "0123abc".to_owned(),
            last_subject: "Demo commit".to_owned(),
            last_time: now - 86_400,
        }),
        git_error: None,
        deps: Some(deps),
        notes: vec![("HANDOFF.md".to_owned(), now - 172_800)],
    }
}

impl ShellView {
    /// Демо-режимы оболочки: ни рабочего файла, ни явного `--config`.
    fn forge_demo(&self) -> bool {
        self.config_path.is_none() && self.working.is_none()
    }

    /// Ручка фокуса контрола экрана по ключу: создаётся один раз и кэшируется.
    fn project_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_project.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Заказать фоновое чтение папки, если его ещё нет. В демо — вымышленные
    /// данные сразу, без диска. Повторный вызов при идущем чтении молчит.
    fn forge_start_read(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.forge_project.loading || self.forge_project.checking {
            return;
        }
        if self.forge_demo() {
            self.forge_project.path = Some(path.clone());
            self.forge_project.data = Some(demo_data(&path));
            self.forge_project.loading = false;
            return;
        }
        self.forge_project.path = Some(path.clone());
        self.forge_project.data = None;
        self.forge_project.loading = true;
        let wanted = path.clone();
        let read = cx.background_executor().spawn(async move { anvil_core::deps::read_project(&path) });
        self.forge_project.task = Some(cx.spawn(async move |this, cx| {
            let data = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_project.task = None;
                // Проект сменился, пока читали: чужой снимок не показываем.
                if this.forge_project_path().is_some_and(|p| anvil_core::source::same_dir(&p, &wanted)) {
                    this.forge_project.data = Some(data);
                    this.forge_project.loading = false;
                }
                cx.notify();
            });
        }));
    }

    /// Перечитать выбранный проект (кнопка «Перечитать»): только чтение,
    /// поэтому доступно и вне рабочего режима; задачи не запускает.
    /// Офлайн-перечитывание снимок зависимостей сбрасывает — кнопка сети
    /// «Проверить» для этого не нужна.
    fn forge_project_refresh(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.forge_project_path() else { return };
        self.forge_project.task = None;
        self.forge_project.loading = false;
        self.forge_project.checking = false;
        self.forge_project.data = None;
        self.forge_project.path = None;
        self.forge_start_read(path, cx);
        cx.notify();
    }

    /// Явная сетевая проверка зависимостей в фоне (кнопка «Проверить»):
    /// crates.io через `cargo update --dry-run` и база RustSec — только в
    /// рабочем профиле (`can_edit()`); в демо и `--config` сети нет вообще,
    /// кнопка там отключена, а метод отказывает до любого запроса.
    fn forge_start_online(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_project.loading || self.forge_project.checking {
            return;
        }
        let Some(path) = self.forge_project_path() else { return };
        let Some(cache) = self.working.as_ref().map(|working| working.cache_dir()) else { return };
        self.forge_project.checking = true;
        let wanted = path.clone();
        let read = cx
            .background_executor()
            .spawn(async move { anvil_core::deps::check_online(&path, &cache, &anvil_core::deps::HttpChecker) });
        self.forge_project.task = Some(cx.spawn(async move |this, cx| {
            let report = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_project.task = None;
                this.forge_project.checking = false;
                // Проект сменился, пока проверяли: чужой отчёт не показываем.
                if this.forge_project_path().is_some_and(|p| anvil_core::source::same_dir(&p, &wanted))
                    && let Some(data) = this.forge_project.data.as_mut()
                {
                    data.deps = Some(report);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Экран выбранного проекта Кузницы: шапка, вкладки с восстановлением
    /// выбора, сводка с карточками git/версии/бинарников и специализированной
    /// карточкой, вкладка зависимостей; остальные вкладки — у соседей.
    pub(super) fn forge_project(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(path) = self.forge_project_path() else {
            let mut page = Self::page_base(palette).text_color(col(palette.text));
            page = page.child(Title::decorative(palette, t("Проект")));
            page = page.child(Note::decorative(palette, t("Проектов не видно")));
            page = page.child(Note::decorative(
                palette,
                t("Добавьте папку, в которой лежат проекты на Rust: Anvil найдёт в ней всё, где есть Cargo.toml."),
            ));
            return page;
        };
        // Вид проекта — из входов Пульта (без чтения диска на кадр); запасной
        // путь для папки вне входов — уже прочитанные cargo-данные.
        let kind =
            self.inputs.iter().find(|input| anvil_core::source::same_dir(&input.path, &path)).map(|input| input.kind);
        let rust = kind == Some(Kind::Rust) || self.forge_project.data.as_ref().is_some_and(|d| d.meta.is_ok());
        // Восстановление вкладки каждого проекта: своя запомненная, видимая
        // виду; уход на другой проект чужую не трогает и не стирает.
        let tab = effective_tab(&self.forge_project.tabs, &path, rust);
        if needs_read(self.forge_project.path.as_deref(), &path, self.forge_project.loading) {
            self.forge_start_read(path.clone(), cx);
        }
        let editable = self.can_edit();
        let data = self.forge_project.data.clone();
        let loading = self.forge_project.loading;
        let changes = data.as_ref().and_then(|d| d.git.as_ref()).map_or(0, |g| g.changes);
        let attention = data.as_ref().and_then(|d| d.deps.as_ref()).map_or(0, anvil_core::deps::attention);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| path.display().to_string());

        let mut page = Self::page_base(palette).text_color(col(palette.text));
        // Шапка: имя, версия и git-бейджи, описание и путь, справа — чтение заново.
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Title::at(
            palette,
            ElementId::from("shell-forge-project-title"),
            name.clone(),
        ));
        if let Some(version) = data.as_ref().and_then(|d| d.meta.as_ref().ok()).and_then(|m| m.version.clone()) {
            header = header.child(Badge::decorative(palette, Tone::Neutral, format!("v{version}")));
        }
        if let Some(git) = data.as_ref().and_then(|d| d.git.as_ref()) {
            if let Some(tag) = &git.last_tag {
                header = header.child(Badge::decorative(palette, Tone::Accent, tag.clone()));
            }
            if git.changes > 0 {
                header = header.child(Badge::decorative(palette, Tone::Warning, t("есть правки")));
            }
        }
        if let Some(kind) = kind.filter(|k| *k != Kind::Rust) {
            header = header.child(Badge::decorative(palette, Tone::Accent, kind.label().to_owned()));
        }
        let refresh_focus = self.project_focus(cx, "refresh");
        header = header.child(
            Button::secondary(palette, "shell-forge-project-refresh", t("Перечитать"))
                .disabled(loading)
                .focus(refresh_focus)
                .on_click(cx, |this, _window, cx| {
                    this.forge_project_refresh(cx);
                }),
        );
        if loading {
            header = header.child(Spinner::new(palette, "shell-forge-project-loading", t("Читаю проект…")).size(14.0));
        }
        page = page.child(header);
        if let Some(description) = data.as_ref().and_then(|d| d.meta.as_ref().ok()).and_then(|m| m.description.clone())
        {
            page = page.child(Note::decorative(palette, description));
        }
        page = page.child(Mono::decorative(palette, path.display().to_string()).color(palette.weak));
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: сборка и обновление отключены")));
        }

        // Вкладки: выбор живёт в `State`, поэтому переживает уход с экрана.
        let visible = tabs_for(rust);
        self.forge_project.focus_tabs.resize_with(visible.len(), || tab_stop_handle(cx));
        let selected = visible.iter().position(|visible_tab| *visible_tab == tab).unwrap_or(0);
        let options: Vec<TabOption> =
            visible.iter().map(|tab| TabOption::new(tab_label(*tab, rust, changes, attention))).collect();
        page = page.child(
            Tabs::new(palette, "shell-forge-project-tabs", t("Разделы проекта"), options, selected)
                .focus_handles(self.forge_project.focus_tabs.clone())
                .on_select(cx, |this, index, _window, cx| {
                    let path = this.forge_project_path();
                    let rust = path.as_ref().is_some_and(|p| {
                        this.inputs.iter().any(|i| i.kind == Kind::Rust && anvil_core::source::same_dir(&i.path, p))
                            || this.forge_project.data.as_ref().is_some_and(|d| d.meta.is_ok())
                    });
                    let tabs = tabs_for(rust);
                    if let (Some(path), Some(tab)) = (path, tabs.get(index)) {
                        remember_tab(&mut this.forge_project.tabs, &path, *tab);
                    }
                    cx.notify();
                }),
        );

        let body = match tab {
            Tab::Summary => self.forge_project_summary(palette, _window, cx, data.as_ref(), kind),
            Tab::Jobs => self.forge_jobs(palette, _window, cx),
            Tab::Release => self.forge_release(palette, _window, cx),
            Tab::Sources => self.forge_sources(palette, _window, cx),
            Tab::Deps => self.forge_project_deps(palette, cx, data.as_ref(), loading),
        };
        page.child(body)
    }

    /// Сводка проекта: ошибки чтения, карточки git/версии/бинарников,
    /// специализированная карточка соседа и заметки проекта.
    fn forge_project_summary(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
        data: Option<&ProjectData>,
        kind: Option<Kind>,
    ) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        match data {
            None => {
                body = body.child(Note::decorative(palette, t("Читаю проект…")));
                return body;
            }
            Some(data) => {
                if let Err(error) = &data.meta {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("cargo metadata не удался")));
                    body = body.child(Note::decorative(palette, error.clone()));
                }
                if let Some(error) = &data.git_error {
                    body = body.child(Badge::decorative(palette, Tone::Danger, t("git не читается")));
                    body = body.child(Note::decorative(palette, error.clone()));
                }
            }
        }
        let data = data.unwrap();

        // Git: ветка, дерево, последний коммит — одной карточкой, как egui.
        let mut git_body = card_body();
        match &data.git {
            Some(git) => {
                let branch = match &git.branch {
                    Some(branch) => branch.clone(),
                    None => t("отсоединённый HEAD").to_owned(),
                };
                git_body =
                    git_body.child(FieldRow::decorative(palette, t("Ветка")).child(Mono::decorative(palette, branch)));
                let tree = if git.changes > 0 {
                    format!("{} {}", git.changes, t("изменений"))
                } else {
                    t("чисто").to_owned()
                };
                let tone = if git.changes > 0 { Tone::Warning } else { Tone::Success };
                git_body = git_body.child(
                    FieldRow::decorative(palette, t("Дерево"))
                        .child(Dot::decorative(palette, tone))
                        .child(div().child(tree)),
                );
                if !git.last_hash.is_empty() {
                    git_body = git_body.child(
                        FieldRow::decorative(palette, t("Последний"))
                            .child(Mono::decorative(palette, git.last_hash.clone()))
                            .child(Note::decorative(palette, anvil_core::i18n::ago(git.last_time))),
                    );
                    if !git.last_subject.is_empty() {
                        git_body = git_body.child(div().child(git.last_subject.clone()));
                    }
                }
            }
            None => {
                let text = if data.git_error.is_some() {
                    t("Состояние не прочитано.")
                } else {
                    t("Папка не под git.")
                };
                git_body = git_body.child(Note::decorative(palette, text));
            }
        }
        let git_card =
            project_card(palette, ElementId::from("shell-forge-project-git"), "Git".to_owned(), Icon::Branch, git_body);

        // Версия: Cargo, тег, пакеты, репозиторий из metadata.
        let mut ver_body = card_body();
        let meta = data.meta.as_ref().ok();
        match (kind, meta) {
            (_, Some(meta)) => {
                ver_body = ver_body.child(
                    FieldRow::decorative(palette, "Cargo")
                        .child(Mono::decorative(palette, meta.version.clone().unwrap_or_else(|| "—".to_owned()))),
                );
                if meta.packages > 1 {
                    ver_body = ver_body.child(
                        FieldRow::decorative(palette, t("Крейтов")).child(div().child(meta.packages.to_string())),
                    );
                }
                if let Some(url) = meta.repository.as_ref().and_then(|s| reqwest::Url::parse(s).ok())
                    && let Some(host) = url.host_str()
                {
                    let label = if host == "github.com" {
                        url.path().trim_matches('/').to_owned()
                    } else {
                        format!("{host}{}", url.path())
                    };
                    ver_body = ver_body.child(
                        FieldRow::decorative(palette, t("Код")).child(div().min_w(px(0.0)).truncate().child(label)),
                    );
                }
            }
            _ if kind == Some(Kind::Rust) => {
                ver_body = ver_body.child(Note::decorative(palette, t("Cargo.toml не прочитан.")));
            }
            _ => {
                ver_body = ver_body.child(Note::decorative(palette, t("неизвестно")));
            }
        }
        if let Some(git) = &data.git {
            let tag = git.last_tag.clone().unwrap_or_else(|| t("нет").to_owned());
            ver_body = ver_body.child(FieldRow::decorative(palette, t("Тег")).child(Mono::decorative(palette, tag)));
        }
        let ver_card = project_card(
            palette,
            ElementId::from("shell-forge-project-version"),
            t("Версия").to_owned(),
            Icon::Package,
            ver_body,
        );

        // Бинарники: имя и пакет, точка запущенного снимка (действия запуска
        // и остановки — во вкладке заданий, не здесь).
        let mut bins_body = card_body();
        match meta {
            Some(meta) if meta.bins.is_empty() => {
                bins_body = bins_body.child(Note::decorative(palette, t("Библиотека: запускать нечего.")));
            }
            Some(meta) => {
                for bin in &meta.bins {
                    let running =
                        self.runs.iter().filter(|run| run.running() && run.name == bin.name).map(|run| run.pid).next();
                    let label = if bin.package == bin.name {
                        bin.name.clone()
                    } else {
                        format!("{} · {}", bin.name, bin.package)
                    };
                    let mut row = div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Dot::decorative(palette, if running.is_some() { Tone::Success } else { Tone::Neutral }))
                        .child(Mono::decorative(palette, label));
                    if let Some(pid) = running {
                        row = row.child(Note::decorative(palette, format!("{} · PID {pid}", t("запущен"))));
                    }
                    bins_body = bins_body.child(row);
                }
            }
            None => {
                bins_body = bins_body.child(Note::decorative(palette, "—"));
            }
        }
        let bins_card = project_card(
            palette,
            ElementId::from("shell-forge-project-bins"),
            t("Бинарники").to_owned(),
            Icon::Terminal,
            bins_body,
        );

        let cards = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(sizes::GAP_X))
            .child(div().flex_1().min_w(px(260.0)).child(git_card))
            .child(div().flex_1().min_w(px(260.0)).child(ver_card));
        let cards = if kind == Some(Kind::Rust) || meta.is_some() {
            cards.child(div().flex_1().min_w(px(260.0)).child(bins_card))
        } else {
            cards
        };
        body = body.child(cards);

        // Специализированная карточка соседа (amber и подобные) — в сводку, как
        // строка amber в egui-карточке проекта.
        body = body.child(self.forge_special(palette, window, cx));

        // Заметки проекта: файлы из корня папки и время их правок.
        let mut notes_body = card_body();
        if data.notes.is_empty() {
            notes_body = notes_body.child(Note::decorative(
                palette,
                t("Здесь появятся HANDOFF.md, TODO.md, SPEC.md и README.md проекта."),
            ));
        } else {
            for (name, modified) in &data.notes {
                notes_body = notes_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Mono::decorative(palette, name.clone()))
                        .child(Note::decorative(
                            palette,
                            format!("{} {}", t("правка"), anvil_core::i18n::ago(*modified)),
                        )),
                );
            }
        }
        body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-notes"),
            t("Заметки").to_owned(),
            Icon::File,
            notes_body,
        ))
    }

    /// Вкладка зависимостей: офлайн-отчёт ядра (прямые зависимости из lockfile,
    /// дубли версий, набор Anvil) и, после явной сетевой проверки рабочего
    /// профиля, совместимые обновления с crates.io и совпадения RustSec.
    /// Само обновление зависимостей запускает вкладка заданий.
    fn forge_project_deps(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        data: Option<&ProjectData>,
        loading: bool,
    ) -> Div {
        let editable = self.can_edit();
        let checking = self.forge_project.checking;
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        let report = data.and_then(|d| d.deps.as_ref());
        let when = match report {
            Some(r) => format!("{} {}", t("Проверено"), anvil_core::i18n::ago(r.checked)),
            None if loading || checking => t("Проверяю…").to_owned(),
            None => t("Ещё не проверяли").to_owned(),
        };
        let check_focus = self.project_focus(cx, "deps-check");
        let head = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Note::decorative(palette, when));
        let head = if loading || checking {
            head.child(Spinner::new(palette, "shell-forge-project-deps-loading", t("Проверяю…")).size(14.0))
        } else {
            head
        };
        // Сеть — только по этой кнопке и только в рабочем профиле: в демо и
        // `--config` она отключена, `forge_start_online` повторно откажет.
        let head = head.child(
            Button::secondary(palette, "shell-forge-project-deps-check", t("Проверить"))
                .disabled(!editable || loading || checking)
                .focus(check_focus)
                .on_click(cx, |this, _window, cx| {
                    this.forge_start_online(cx);
                }),
        );
        body = body.child(head);
        if !editable {
            body = body.child(Note::decorative(palette, t("Проверка в сети доступна только в рабочем профиле.")));
        }

        let Some(report) = report else {
            body = body.child(Note::decorative(palette, t("Зависимости ещё не проверены")));
            body = body
                .child(Note::decorative(palette, t("Anvil сверит Cargo.lock с прямыми зависимостями из Cargo.toml.")));
            return body;
        };
        if let Some(error) = &report.error {
            let heading = if error.starts_with("Cargo.lock") {
                t("Cargo.lock не прочитан")
            } else {
                t("crates.io не ответил")
            };
            body = body.child(Badge::decorative(palette, Tone::Warning, heading));
            body = body.child(Note::decorative(palette, error.clone()));
        }
        if let Some(error) = &report.rustsec_error {
            body = body.child(Badge::decorative(palette, Tone::Warning, t("RustSec не обновился")));
            body = body.child(Note::decorative(palette, error.clone()));
        }

        // Уязвимости — первыми, как egui-вкладка.
        if !report.advisories.is_empty() {
            let mut adv_body = card_body();
            for hit in &report.advisories {
                adv_body = adv_body.child(advisory_row(palette, hit));
            }
            adv_body = adv_body.child(Note::decorative(
                palette,
                t("Обычно помогает «Обновить совместимые»; если исправление только в новой мажорной версии — обновить её руками."),
            ));
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-advisories"),
                "RustSec".to_owned(),
                Icon::Warning,
                adv_body,
            ));
        }

        // Совместимые обновления с crates.io — только после сетевой проверки.
        if report.online_checked {
            let mut upd_body = card_body();
            if report.updates.is_empty() {
                upd_body = upd_body.child(Note::decorative(palette, t("Всё уже на последних совместимых версиях.")));
            }
            for change in report.updates.iter().filter(|c| c.direct) {
                upd_body = upd_body.child(change_row(palette, change));
            }
            let chained: Vec<&Change> = report.updates.iter().filter(|c| !c.direct).collect();
            if !chained.is_empty() {
                upd_body = upd_body.child(Note::decorative(palette, format!("{} {}", t("По цепочке:"), chained.len())));
                for change in chained {
                    upd_body = upd_body.child(change_row(palette, change));
                }
            }
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-updates"),
                t("Совместимые обновления").to_owned(),
                Icon::Hammer,
                upd_body,
            ));

            // Новые мажорные версии и то, что держат требования других пакетов.
            let held_back: Vec<&Change> = report.held.iter().filter(|c| c.compatible()).collect();
            if !report.majors().is_empty() || !held_back.is_empty() {
                let mut held_body = card_body();
                if report.majors().is_empty() {
                    held_body =
                        held_body.child(Note::decorative(palette, t("У прямых зависимостей мажорных обновлений нет.")));
                } else {
                    held_body = held_body.child(Note::decorative(
                        palette,
                        t("Сами не обновляются: API мог поменяться. Посмотрите, что нового, и поднимите руками."),
                    ));
                    for change in report.majors() {
                        held_body = held_body.child(change_row(palette, change));
                    }
                }
                if !held_back.is_empty() {
                    held_body = held_body.child(Note::decorative(
                        palette,
                        format!("{} {}", t("Держат требования других пакетов:"), held_back.len()),
                    ));
                    for change in held_back {
                        held_body = held_body.child(change_row(palette, change));
                    }
                }
                body = body.child(project_card(
                    palette,
                    ElementId::from("shell-forge-project-deps-held"),
                    t("Новые мажорные версии").to_owned(),
                    Icon::Rocket,
                    held_body,
                ));
            }
        }

        // Прямые зависимости: имя и версия из lockfile, как строки egui-вкладки.
        let mut direct_body = card_body();
        if report.direct.is_empty() {
            direct_body = direct_body.child(Note::decorative(palette, t("Прямых зависимостей не найдено.")));
        } else {
            for (name, version) in &report.direct {
                direct_body = direct_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(div().child(name.clone()))
                        .child(Mono::decorative(palette, version.clone()).color(palette.weak)),
                );
            }
        }
        direct_body = direct_body.child(
            FieldRow::decorative(palette, t("Пакетов в Cargo.lock")).child(div().child(report.total().to_string())),
        );
        body = body.child(project_card(
            palette,
            ElementId::from("shell-forge-project-deps-direct"),
            format!("{} · {}", t("Прямые зависимости"), report.direct.len()),
            Icon::Package,
            direct_body,
        ));

        if !report.duplicates.is_empty() {
            let mut dup_body = card_body();
            for (name, versions) in &report.duplicates {
                dup_body = dup_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(div().child(name.clone()))
                        .child(Mono::decorative(palette, versions.join(", ")).color(palette.weak)),
                );
            }
            dup_body = dup_body.child(Note::decorative(
                palette,
                t("Несколько версий одного пакета в Cargo.lock: так бывает, когда требования расходятся."),
            ));
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-duplicates"),
                t("Несколько версий в Cargo.lock").to_owned(),
                Icon::Warning,
                dup_body,
            ));
        }

        if let Some(kit) = &report.kit {
            let current = kit.tag.clone().unwrap_or_else(|| format!("{} {}", t("коммит"), kit.commit));
            let mut kit_body = card_body();
            kit_body = kit_body
                .child(FieldRow::decorative(palette, t("Набор Anvil")).child(Mono::decorative(palette, current)));
            kit_body = kit_body.child(Note::decorative(palette, t("Свежесть тега набора офлайн не проверяется.")));
            body = body.child(project_card(
                palette,
                ElementId::from("shell-forge-project-deps-kit"),
                t("Набор Anvil").to_owned(),
                Icon::Hammer,
                kit_body,
            ));
        }

        if report.online_checked {
            body.child(Note::decorative(palette, t("Обновить совместимые зависимости можно во вкладке заданий.")))
        } else {
            body.child(Note::decorative(
                palette,
                t("Обновления и уязвимости офлайн не проверяются: совместимые обновления — во вкладке заданий."),
            ))
        }
    }
}

/// Строка совпадения RustSec: вид, пакет с версией, id и что с исправлением.
fn advisory_row(palette: Palette, hit: &AdvisoryHit) -> Div {
    let (tone, kind) = match hit.informational.as_deref() {
        None => (Tone::Danger, t("уязвимость")),
        Some("unsound") => (Tone::Danger, t("небезопасно")),
        Some("unmaintained") => (Tone::Warning, t("не поддерживается")),
        Some(_) => (Tone::Neutral, t("заметка")),
    };
    let fixed = if hit.patched.is_empty() {
        t("исправления пока нет").to_owned()
    } else {
        format!("{} {}", t("исправлено:"), hit.patched.join(", "))
    };
    let text = if hit.title.is_empty() { fixed } else { format!("{} · {fixed}", hit.title) };
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Badge::decorative(palette, tone, kind))
                .child(div().child(format!("{} {}", hit.package, hit.version)))
                .child(Mono::decorative(palette, hit.id.clone()).color(palette.weak)),
        )
        .child(Note::decorative(palette, text))
}

/// Строка обновления: имя и `from → to`, как строки egui-вкладки.
fn change_row(palette: Palette, change: &Change) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(div().child(change.name.clone()))
        .child(Mono::decorative(palette, format!("{} → {}", change.from, change.to)).color(palette.weak))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_filter_deps_for_non_rust() {
        assert_eq!(tabs_for(true).len(), 5);
        assert_eq!(tabs_for(true).last(), Some(&Tab::Deps));
        let non_rust = tabs_for(false);
        assert_eq!(non_rust, [Tab::Summary, Tab::Jobs, Tab::Release, Tab::Sources]);
        assert!(!non_rust.contains(&Tab::Deps));
    }

    #[test]
    fn restore_tab_keeps_saved_visible_tab() {
        assert_eq!(restore_tab(Tab::Deps, true), Tab::Deps);
        assert_eq!(restore_tab(Tab::Jobs, false), Tab::Jobs);
        assert_eq!(restore_tab(Tab::Sources, true), Tab::Sources);
        // Сохранённая вкладка невидима виду проекта — восстановление к сводке.
        assert_eq!(restore_tab(Tab::Deps, false), Tab::Summary);
    }

    #[test]
    fn tab_labels_carry_counts_only_when_positive() {
        assert_eq!(tab_label(Tab::Summary, true, 3, 2), "Сводка");
        assert_eq!(tab_label(Tab::Sources, true, 0, 2), "Источники");
        assert_eq!(tab_label(Tab::Sources, true, 3, 0), "Источники · 3");
        assert_eq!(tab_label(Tab::Deps, true, 0, 2), "Зависимости · 2");
        assert_eq!(tab_label(Tab::Deps, true, 0, 0), "Зависимости");
        assert_eq!(tab_label(Tab::Deps, false, 0, 2), "Зависимости");
    }

    #[test]
    fn needs_read_only_for_changed_path_not_loading() {
        let a = Path::new(r"E:\demo\lantern");
        let b = Path::new(r"E:\demo\mirage");
        assert!(needs_read(None, a, false));
        assert!(!needs_read(Some(a), a, false));
        assert!(needs_read(Some(a), b, false));
        assert!(!needs_read(Some(a), b, true), "идущее чтение второй запрос не запускает");
        assert!(!needs_read(None, a, true));
    }

    #[test]
    fn demo_data_is_invented_and_complete() {
        let data = demo_data(Path::new(r"E:\demo\lantern"));
        let meta = data.meta.expect("демо-meta собрана в памяти");
        assert_eq!(meta.version.as_deref(), Some("0.2.0"));
        assert_eq!(meta.bins.len(), 2);
        let git = data.git.expect("демо-git");
        assert_eq!(git.branch.as_deref(), Some("main"));
        assert_eq!(git.last_tag.as_deref(), Some("v0.2.0"));
        let deps = data.deps.expect("демо-зависимости");
        assert_eq!(deps.direct.len(), 2);
        assert_eq!(deps.kit.and_then(|k| k.tag).as_deref(), Some("kit-v0.3.0"));
        assert!(!data.notes.is_empty());
    }

    #[test]
    fn state_default_is_summary_unloaded() {
        let state = State::default();
        assert!(state.tabs.is_empty());
        assert!(state.path.is_none() && state.data.is_none() && !state.loading && !state.checking);
        assert_eq!(effective_tab(&state.tabs, Path::new(r"E:\demo\lantern"), true), Tab::Summary);
    }

    #[test]
    fn tab_restoration_is_per_project() {
        let lantern = Path::new(r"E:\demo\lantern");
        let mirage = Path::new(r"E:\demo\mirage");
        let iqube = Path::new(r"E:\demo\iqube");
        let mut tabs: HashMap<String, Tab> = HashMap::new();
        // Старого выбора нет — сводка; выбор запоминается за своим проектом.
        assert_eq!(effective_tab(&tabs, lantern, true), Tab::Summary);
        remember_tab(&mut tabs, lantern, Tab::Deps);
        remember_tab(&mut tabs, mirage, Tab::Sources);
        // Уход на другой проект и возврат — каждый со своей вкладкой, регистр пути не важен.
        assert_eq!(effective_tab(&tabs, mirage, true), Tab::Sources);
        assert_eq!(effective_tab(&tabs, Path::new(r"e:\DEMO\Lantern"), true), Tab::Deps);
        // Не-Rust проект: запомненная Deps невидима — пока сводка, но запись не стерта.
        remember_tab(&mut tabs, iqube, Tab::Deps);
        assert_eq!(effective_tab(&tabs, iqube, false), Tab::Summary);
        assert_eq!(tabs.get(&tab_key(iqube)), Some(&Tab::Deps), "запись пережила показ сводки");
        assert_eq!(effective_tab(&tabs, lantern, true), Tab::Deps, "чужие проекты не тронуты");
    }
}
