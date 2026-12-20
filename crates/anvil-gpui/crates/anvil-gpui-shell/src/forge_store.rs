//! «Магазин программ» GPUI (задача 7.5 OpenSpec `migrate-anvil-desktop`):
//! каталог, установка и обновление по egui-образцам (`crates/anvil/src/ui/store.rs`,
//! `ui/install.rs`, `src/store.rs`). Разбор выпусков и установка локального архива —
//! общее ядро (`anvil_core::store` поверх `anvil-update`); здесь — экран, поиск,
//! фильтр, карточки и фоновая постановка через `anvil-update` (SHA-256 сверяется
//! с `SHA256SUMS` выпуска до распаковки, прежняя версия остаётся для отката).
//!
//! Чего здесь нет и почему: выпуски GitHub читает поток GitHub (задача 7.2,
//! другой исполнитель) — экран показывает готовый каталог `State`, в демо это
//! вымышленный набор. Установка и обновление — только в рабочем режиме
//! (`can_edit()`): в демо и read-only все действия отключены целиком, а не
//! молча игнорируют нажатия. Токен для приватных репозиториев берётся из того
//! же хранилища, что и поток GitHub, когда он подключён (7.2); до этого
//! скачивание идёт по публичным адресам архивов.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use anvil_core::installs;
use anvil_core::store::{self as store_core, Filter, Program, Repo, State as ProgramState};
use anvil_core::deck::bin_display_name;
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
        },
        EmptyRepo {
            repo: Repo { owner: "demo".into(), name: "broken".into() },
            description: None,
            error: Some("HTTP 404".into()),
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
            search_text: Rc::new(RefCell::new(String::new())),
            search_field: None,
            focus: HashMap::new(),
        }
    }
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

/// Скачать `SHA256SUMS`, сверить сумму и поставить архив в установленный
/// расклад бинарника — в фоне, блокирующимся клиентом `anvil-update` так же,
/// как egui-задача `download` (`jobs.rs`). Токена пока нет (хранилище ключей
/// придёт с потоком GitHub, 7.2): адреса — публичные `browser_download_url`.
fn install_blocking(download: store_core::Download, root: PathBuf) -> Result<PathBuf, String> {
    use anvil_update::install::Source;
    let http = reqwest::blocking::Client::builder()
        .user_agent(concat!("anvil/", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let sums = anvil_update::install::fetch_text(&http, Source::public(&download.sums_url))?;
    let expected = anvil_update::expected_sum(&sums, &download.asset)
        .ok_or_else(|| format!("{} is not listed in SHA256SUMS", download.asset))?;
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let layout = anvil_update::Layout::Managed { root: root.clone() };
    let exe_name = format!("{}{}", download.bin, std::env::consts::EXE_SUFFIX);
    anvil_update::install::install_archive(
        &http,
        &layout,
        Source::public(&download.asset_url),
        &download.asset,
        &expected,
        &download.version,
        std::ffi::OsStr::new(&exe_name),
        |_done, _total| {},
    )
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

    /// Поставить или обновить программу из выпуска, в фоне; ход — в карточке.
    /// Только рабочий режим: без `can_edit()` — отказ до любого скачивания.
    fn store_install(&mut self, program: &Program, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let bin = program.bin.clone();
        if matches!(self.forge_store.jobs.get(&bin), Some(Job::Running)) {
            return;
        }
        let Some(download) = store_core::download_for(&bin, &program.release) else {
            self.push_toast(
                format!("{bin}: {}", t("В выпуске нет архива по соглашению или SHA256SUMS")),
                Tone::Danger,
                cx,
            );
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
                    cx.notify();
                });
            }),
        );
        cx.notify();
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
        let entries = self.forge_store.entries.clone();
        let states: Vec<ProgramState> = entries.iter().map(|e| self.store_state_of(e)).collect();
        let updates: Vec<Program> = entries
            .iter()
            .zip(&states)
            .filter(|(e, s)| matches!(s, ProgramState::Update(_)) && !self.forge_store.jobs.contains_key(&e.program.bin))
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
                .disabled(self.forge_store.loading)
                .focus(refresh_focus)
                .on_click(cx, |this, _window, cx| {
                    // Выпуски перечитает поток GitHub (7.2); здесь — живой снимок установок.
                    this.refresh_live(cx);
                    this.forge_store.read_at = anvil_core::i18n::now();
                    cx.notify();
                }),
        );
        page = page.child(header);

        let read_note = if self.forge_store.read_at > 0 {
            format!(" · {} {}", t("выпуски прочитаны"), anvil_core::i18n::ago(self.forge_store.read_at))
        } else {
            String::new()
        };
        page = page.child(Note::decorative(palette, format!("{}{read_note}", t("Репозитории"))));
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("Настройки сейчас нельзя менять: оболочка работает без сохранения (демо или файл настроек недоступен для записи)."),
            ));
            page = page.child(Note::decorative(
                palette,
                t("Демо-каталог: адреса вымышлены, установка и удаление отключены."),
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

        // Репозитории без программ: сворачиваемый список внизу, как в egui.
        if !self.forge_store.empty.is_empty() {
            let label = format!(
                "{} · {}",
                if self.forge_store.show_empty { t("Скрыть без выпусков") } else { t("Показать без выпусков") },
                self.forge_store.empty.len()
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
                for empty in self.forge_store.empty.clone() {
                    let mut row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
                    row = row.child(Mono::decorative(palette, empty.repo.slug()));
                    if let Some(error) = &empty.error {
                        row = row.child(Badge::decorative(palette, Tone::Danger, error.clone()));
                    } else {
                        row = row.child(Badge::decorative(palette, Tone::Neutral, t("нет выпусков")));
                    }
                    if let Some(description) = &empty.description {
                        row = row.child(Note::decorative(palette, description.clone()));
                    }
                    page = page.child(row);
                }
            }
        }
        page
    }
}
