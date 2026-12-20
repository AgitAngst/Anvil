//! Маршрут «Добавить проект» и GitHub выбранного проекта GPUI (задача 7.2 OpenSpec
//! `migrate-anvil-desktop`): те же три вкладки и состояния, что окно egui
//! (`crates/anvil/src/ui/add_project.rs`), плюс CI и выпуски проекта из
//! `ui/github.rs`. Общая логика — `anvil_core::sources` и `anvil_core::github`
//! (список аккаунта, разбор адреса, видимость, сборка `Remote`); сеть здесь —
//! только по нажатию и только в рабочем режиме: все действия гейтит `can_edit()`,
//! в демо и read-only экран честно показывает состояния и кнопки отключены.
//! Токен по явному запросу ищет ядро (`find_token`: хранилище Windows, иначе git) —
//! тот же, что у egui; без токена список аккаунта в сеть не ходит вовсе
//! (`list_repos` в ядре). Авторизация — только на `api.github.com`, без редиректов;
//! секрет в ошибки и журналы не попадает (ошибки без URL, статусы статичны).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use anvil_core::github::{AccountRepo, Auth, Fetcher, Remote, Repo, RunState, Target, TokenSource, run_word};
use anvil_core::sources::LocalRepo;
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{TabOption, Tabs};
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Badge, Button, Divider, Dot, ErrorLine, Mono, Note, SectionLabel, Spinner, TextInput, Title, Tone, WarningLine,
};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Role, Task, Window, div, px};

use super::{Route, ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние маршрута: вкладка добавления, список аккаунта, клонирование и
/// сведения GitHub выбранного проекта. Поля ввода создаются лениво при первом
/// показе (как поля настроек) и кэшируются здесь же: вид их создаёт один раз.
#[derive(Default)]
pub(super) struct State {
    /// 0 — «С GitHub», 1 — «Папка», 2 — «Адрес».
    tab: usize,
    /// Репозитории аккаунта или причина, почему списка нет; `None` — ещё не спрашивали.
    account: Option<Result<Vec<AccountRepo>, String>>,
    loading: bool,
    /// Что клонируется сейчас.
    cloning: Option<Repo>,
    /// Ошибка последнего клонирования.
    error: Option<String>,
    /// Сведения GitHub проекта по `remote_path` (пути из `forge_project_path`).
    remote: Option<Remote>,
    remote_path: Option<PathBuf>,
    remote_loading: bool,
    auth: Option<Auth>,
    /// Тексты полей по ключу (`filter`, `address`): холдеры, как у палитры.
    texts: HashMap<String, Rc<RefCell<String>>>,
    pub(super) fields: HashMap<String, Entity<TextInput>>,
    dyn_focus: HashMap<String, FocusHandle>,
    /// Фоновые задачи маршрута по ключу: ручка в карте держит задачу живой.
    tasks: HashMap<String, Task<()>>,
}

/// Тон бейджа прогона — как `run_tone` в egui (`ui/github.rs`).
fn run_tone(state: RunState) -> Tone {
    match state {
        RunState::Success => Tone::Success,
        RunState::Failure => Tone::Danger,
        RunState::Running | RunState::Queued => Tone::Accent,
        RunState::Cancelled | RunState::Other => Tone::Neutral,
    }
}

/// Размер файла как в egui (`ui/github.rs`): МБ с десятой, иначе КБ.
fn size_text(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1.0 { format!("{mb:.1} {}", t("МБ")) } else { format!("{} {}", bytes.div_ceil(1024), t("КБ")) }
}

/// Включить вид проекта по маркерам папки (как `enable_kind_of` в настройках):
/// папку только что добавили к корням — проекты в ней должны находиться.
fn enable_kind_of(config: &mut anvil_core::config::Config, dir: &Path) {
    let want = if dir.join("Cargo.toml").exists() {
        Some("rust")
    } else if dir.join("project.godot").exists() {
        Some("godot")
    } else if dir.join("Assets").join("ProjectSettings").join("ProjectVersion.txt").exists() {
        Some("unity")
    } else {
        None
    };
    if let Some(kind) = want
        && !config.kinds.iter().any(|k| k.eq_ignore_ascii_case(kind))
    {
        config.kinds.push(kind.to_owned());
    }
}

/// Адрес из ответа GitHub можно показывать ссылкой только на самом github.com по https.
fn github_https_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com")?;
    (rest.starts_with('/') && rest.len() > 1 && !rest.contains([' ', '\n', '\r', '\t'])).then(|| url.to_owned())
}

/// Кликабельная ссылка на github.com через gpui (`open_url`); невалидный адрес — обычный текст.
fn github_link(palette: Palette, id: ElementId, label: impl Into<String>, url: &str) -> Option<Div> {
    let url = github_https_url(url)?;
    let label: String = label.into();
    Some(
        div().child(
            div()
                .id(id)
                .role(Role::Link)
                .aria_label(label.clone())
                .cursor_pointer()
                .text_color(col(palette.accent_text))
                .child(label)
                .on_click(move |_event, _window, cx| cx.open_url(url.as_str())),
        ),
    )
}

/// Сеть для ядра: `reqwest` blocking в фоновом исполнителе оболочки. Авторизация —
/// только `Authorization: Bearer` на `api.github.com`; редиректы запрещены политикой
/// клиента (токен не уедет на чужой хост), абсолютные пути отклоняются до сети.
/// Ошибки — без URL и без секрета: статичные статусы и `without_url()`.
struct ReqwestFetcher {
    client: Option<reqwest::blocking::Client>,
    token: Option<String>,
}

impl ReqwestFetcher {
    fn with_token(token: Option<String>) -> Self {
        let client = reqwest::blocking::Client::builder()
            .user_agent(concat!("anvil-gpui/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(20))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .ok();
        Self { client, token }
    }
}

impl Fetcher for ReqwestFetcher {
    fn get(&self, path: &str) -> Result<(serde_json::Value, Option<u32>), String> {
        // Только относительные пути API: абсолютный адрес не даём клиенту вовсе.
        if path.contains("://") || path.starts_with("//") {
            return Err("bad api path".to_owned());
        }
        let http = self.client.as_ref().ok_or("HTTP client is unavailable")?;
        let mut request = http
            .get(format!("https://api.github.com{path}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28");
        if let Some(token) = self.token.as_deref().filter(|t| !t.is_empty()) {
            request = request.bearer_auth(token);
        }
        let response = request.send().map_err(|e| e.without_url().to_string())?;
        let status = response.status();
        let remaining =
            response.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
        if status.is_success() {
            return response
                .json::<serde_json::Value>()
                .map(|v| (v, remaining))
                .map_err(|e| e.without_url().to_string());
        }
        Err(match status.as_u16() {
            401 => "401: token rejected".to_owned(),
            403 | 429 if remaining == Some(0) => "rate limit".to_owned(),
            404 => "404: not visible (private repository without a token?)".to_owned(),
            code => format!("HTTP {code}"),
        })
    }
}

impl ShellView {
    /// Ручка фокуса controls маршрута по строковому ключу: создаётся один раз
    /// и кэшируется — новая ручка каждый кадр теряла бы место в Tab.
    fn sources_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_sources.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Текст поля по ключу из общего холдера (пишет `on_change` поля).
    fn forge_text(&self, key: &str) -> String {
        self.forge_sources.texts.get(key).map_or_else(String::new, |text| text.borrow().clone())
    }

    /// Поле ввода маршрута: сущность создаётся один раз на ключ, текст уходит
    /// в холдер, вид будит `on_change` через слабую ссылку (приём палитры).
    fn forge_field(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        key: &'static str,
        search: bool,
        name: &'static str,
        placeholder: &'static str,
    ) -> Entity<TextInput> {
        if let Some(field) = self.forge_sources.fields.get(key) {
            return field.clone();
        }
        let focus = tab_stop_handle(cx);
        let text: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let shared = Rc::clone(&text);
        let weak = cx.entity().downgrade();
        let id = format!("shell-forge-sources-{key}");
        let field = cx.new(|_cx| {
            let input = if search {
                TextInput::search(palette, t(name), t(placeholder), t("Очистить поиск"), focus)
            } else {
                TextInput::new(palette, t(name), focus.clone()).placeholder(t(placeholder))
            };
            input.element_id(ElementId::from(id)).on_change(move |value, _window, cx| {
                *shared.borrow_mut() = value.to_owned();
                let _ = weak.update(cx, |_this, cx| cx.notify());
            })
        });
        self.forge_sources.texts.insert(key.to_owned(), text);
        self.forge_sources.fields.insert(key.to_owned(), field.clone());
        field
    }

    /// Спросить список репозиториев аккаунта в фоне (только рабочий режим, по явному запросу).
    /// Токен ищет ядро в фоне; без него ядро в сеть не ходит — придёт `Err("no token")`, как в egui.
    /// Токен живёт только в локальной переменной фона и в заголовке запроса к api.github.com.
    fn forge_refresh_account(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_sources.loading {
            return;
        }
        self.forge_sources.loading = true;
        self.forge_sources.error = None;
        let read = cx.background_executor().spawn(async move {
            let (token, source) = anvil_core::github::find_token();
            let fetcher = ReqwestFetcher::with_token(token.clone());
            let repos = anvil_core::github::list_repos(&fetcher, token.is_some());
            let auth = anvil_core::github::auth(&fetcher, token.as_deref(), source);
            (repos, auth)
        });
        let task = cx.spawn(async move |this, cx| {
            let (repos, auth) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_sources.loading = false;
                this.forge_sources.tasks.remove("account");
                this.forge_sources.auth = Some(auth);
                if let Ok(list) = &repos
                    && this.config.seen_repos.is_none()
                {
                    // Первый список — точка отсчёта: «новыми» считаются только те, что появятся после него.
                    let backup = this.config.seen_repos.clone();
                    this.config.seen_repos = Some(anvil_core::sources::slugs(list));
                    if !this.save_settings(cx) {
                        this.config.seen_repos = backup;
                    }
                }
                this.forge_sources.account = Some(repos);
                cx.notify();
            });
        });
        self.forge_sources.tasks.insert("account".to_owned(), task);
    }

    /// Спросить сведения GitHub выбранного проекта в фоне (только рабочий режим, по явному запросу).
    /// Токен — тот же `find_token` ядра; без него запросы публичные, список аккаунта не затронут.
    pub(super) fn forge_refresh_remote(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_sources.remote_loading {
            return;
        }
        let Some(path) = self.forge_project_path() else { return };
        let Some(repo) = anvil_core::sources::origin_repo(&path) else { return };
        let target =
            Target { path: path.clone(), repo, branch: anvil_core::sources::head_branch(&path), releases: None };
        self.forge_sources.remote_loading = true;
        let read = cx.background_executor().spawn(async move {
            let (token, source) = anvil_core::github::find_token();
            let fetcher = ReqwestFetcher::with_token(token.clone());
            let remote = anvil_core::github::remote(&fetcher, &target, anvil_core::i18n::now());
            let auth = anvil_core::github::auth(&fetcher, token.as_deref(), source);
            (remote, auth)
        });
        let task = cx.spawn(async move |this, cx| {
            let (remote, auth) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_sources.remote_loading = false;
                this.forge_sources.tasks.remove("remote");
                if !this.can_edit()
                    || this.forge_sources.remote_path.as_ref() != Some(&path)
                    || this.forge_project_path().as_ref() != Some(&path)
                {
                    cx.notify();
                    return;
                }
                this.forge_sources.remote = Some(remote);
                this.forge_sources.auth = Some(auth);
                cx.notify();
            });
        });
        self.forge_sources.tasks.insert("remote".to_owned(), task);
    }

    /// Снимок сведений GitHub для вкладок проекта (`forge_project`): смена
    /// проекта сбрасывает прежние сведения, как на маршруте источников, —
    /// чужие прогоны и выпуски не показываются. Только чтение состояния.
    pub(super) fn forge_remote_snapshot(&mut self, path: &Path) -> (Option<Remote>, bool) {
        if self.forge_sources.remote_path.as_deref() != Some(path) {
            self.forge_sources.remote = None;
            self.forge_sources.auth = None;
            self.forge_sources.remote_path = Some(path.to_path_buf());
        }
        (self.forge_sources.remote.clone(), self.forge_sources.remote_loading)
    }

    /// Клонировать репозиторий в папку клонов в фоне (только рабочий режим).
    /// Итог — как `apply_cloned` в egui: вид проекта, корень при нужде, перескан.
    fn forge_start_clone(&mut self, repo: Repo, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_sources.cloning.is_some() {
            return;
        }
        let Some(root) = anvil_core::sources::clone_root(&self.config) else {
            self.forge_sources.error = Some(t("Сначала добавьте папку с проектами: в неё Anvil клонирует.").to_owned());
            cx.notify();
            return;
        };
        self.forge_sources.error = None;
        self.forge_sources.cloning = Some(repo.clone());
        let read = cx.background_executor().spawn(async move {
            let result = anvil_core::sources::clone_blocking(&repo, &root);
            (repo, result)
        });
        let task = cx.spawn(async move |this, cx| {
            let (repo, result) = read.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_sources.cloning = None;
                this.forge_sources.tasks.remove("clone");
                match result {
                    Ok(path) => {
                        enable_kind_of(&mut this.config, &path);
                        let inside = this
                            .config
                            .roots
                            .iter()
                            .any(|r| anvil_core::source::same_dir(r, &path) || path.starts_with(r));
                        let backup = this.config.roots.clone();
                        if !inside {
                            this.config.roots.push(path.clone());
                        }
                        if this.save_settings(cx) {
                            this.push_toast(format!("{} {}", repo.slug(), t("склонирован")), Tone::Success, cx);
                            this.refresh_all(cx);
                        } else {
                            this.config.roots = backup;
                        }
                    }
                    Err(e) => this.forge_sources.error = Some(format!("{}: {e}", repo.slug())),
                }
                cx.notify();
            });
        });
        self.forge_sources.tasks.insert("clone".to_owned(), task);
    }

    /// Добавить папку с проектами из вкладки «Папка»: выбор папки, дедуп,
    /// вид проекта, запись, перескан (как `settings_add_root` в настройках).
    fn forge_add_root(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Выбрать папку…").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if this.config.roots.iter().any(|r| anvil_core::source::same_dir(r, &dir)) {
                    return;
                }
                enable_kind_of(&mut this.config, &dir);
                this.config.roots.push(dir);
                if this.save_settings(cx) {
                    this.refresh_all(cx);
                }
            });
        })
        .detach();
    }

    /// Сменить папку клонов: выбор папки и запись с откатом при отказе.
    fn forge_choose_clone_dir(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Папка клонов").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if !this.can_edit() {
                    return;
                }
                let backup = this.config.clone_dir.clone();
                this.config.clone_dir = Some(dir);
                if !this.save_settings(cx) {
                    this.config.clone_dir = backup;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Маршрут «Добавить проект»: вкладки GitHub/Папка/Адрес, куда клонируется,
    /// и сведения GitHub выбранного проекта Кузницы.
    pub(super) fn forge_sources(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let _ = window;
        // Локальные репозитории Пульта для отметки «Подключён»: origin читает ядро с диска.
        let locals: Vec<LocalRepo> = self
            .inputs
            .iter()
            .filter_map(|p| {
                anvil_core::sources::origin_repo(&p.path).map(|repo| LocalRepo { repo, path: p.path.clone() })
            })
            .collect();
        let tab_handles: Vec<FocusHandle> = (0..3).map(|i| self.sources_focus(cx, &format!("tab:{i}"))).collect();
        let mut page = Self::page_base(palette)
            .text_color(col(palette.text))
            .child(Title::decorative(palette, t("Добавить проект")))
            .child(
                Tabs::new(
                    palette,
                    "shell-forge-sources-tabs",
                    t("Способ добавления проекта"),
                    vec![TabOption::new(t("С GitHub")), TabOption::new(t("Папка")), TabOption::new(t("Адрес"))],
                    self.forge_sources.tab,
                )
                .focus_handles(tab_handles)
                .on_select(cx, |this, index, _window, cx| {
                    this.forge_sources.tab = index;
                    this.forge_sources.error = None;
                    cx.notify();
                }),
            );
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("Действия сейчас недоступны: оболочка работает без сохранения (демо или файл настроек недоступен для записи)."),
            ));
        }
        let tab = self.forge_sources.tab;
        let body = match tab {
            0 => self.forge_github_tab(palette, cx, &locals),
            1 => self.forge_folder_tab(palette, cx),
            _ => self.forge_address_tab(palette, cx),
        };
        page = page.child(body);
        if let Some(error) = self.forge_sources.error.clone() {
            page = page.child(ErrorLine::at(
                palette,
                ElementId::from("shell-forge-sources-error"),
                format!("{}: {error}", t("Не удалось клонировать")),
            ));
        }
        if tab != 1 {
            page = page.child(self.forge_clone_target(palette, cx));
        }
        page.child(self.forge_github_project(palette, cx))
    }

    /// Вкладка «С GitHub»: состояния egui один в один (загрузка, нет токена, ошибка, список).
    fn forge_github_tab(&mut self, palette: Palette, cx: &mut Context<Self>, locals: &[LocalRepo]) -> Div {
        let editable = self.can_edit();
        let loading = self.forge_sources.loading;
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let refresh_focus = self.sources_focus(cx, "account-refresh");
        body = body.child(
            div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(
                Button::ghost(palette, "shell-forge-account-refresh", t("Обновить список"))
                    .disabled(!editable || loading)
                    .focus(refresh_focus)
                    .on_click(cx, |this, _window, cx| this.forge_refresh_account(cx)),
            ),
        );
        // Клон до match: список нужен живой на весь arm, а руки полей берут `&mut self`.
        let account = self.forge_sources.account.clone();
        match &account {
            None if loading => {
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Spinner::new(palette, "shell-forge-account-loading", t("Спрашиваю GitHub…")).size(14.0))
                        .child(Note::decorative(palette, t("Спрашиваю GitHub…"))),
                );
            }
            None => {
                body = body.child(Note::decorative(palette, t("Список ещё не загружен.")));
            }
            Some(Err(e)) if e == "no token" => {
                body = body
                    .child(div().flex().flex_col().gap(px(sizes::GAP_Y))
                        .child(div().child(t("Нужен токен GitHub")))
                        .child(Note::decorative(
                            palette,
                            t("Добавьте его в Настройки → Кузница: Anvil покажет ваши репозитории и сможет их клонировать."),
                        )))
                    .child(
                        Button::secondary(palette, "shell-forge-open-settings", t("Открыть настройки"))
                            .disabled(!editable)
                            .focus(self.sources_focus(cx, "open-settings"))
                            .on_click(cx, |this, _window, cx| this.goto(Route::Settings, cx)),
                    );
            }
            Some(Err(e)) => {
                let text = match anvil_core::sources::explain_key(e) {
                    Some(key) => t(key).to_owned(),
                    None => format!("{}: {e}", t("GitHub не ответил")),
                };
                body = body
                    .child(
                        WarningLine::at(
                            palette,
                            ElementId::from("shell-forge-account-error"),
                            t("GitHub не отдал список"),
                        )
                        .label(text),
                    )
                    .child(
                        Button::secondary(palette, "shell-forge-account-retry", t("Повторить"))
                            .disabled(!editable || loading)
                            .focus(self.sources_focus(cx, "account-retry"))
                            .on_click(cx, |this, _window, cx| this.forge_refresh_account(cx)),
                    );
            }
            Some(Ok(list)) => {
                let filter = self.forge_text("filter");
                let rows = anvil_core::sources::filter_repos(list, &filter);
                let field = self.forge_field(palette, cx, "filter", true, "Найти репозиторий", "Найти репозиторий");
                let mut head = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                head = head
                    .child(div().w(px(300.0)).flex_none().child(field))
                    .child(Note::decorative(palette, format!("{}: {}", t("Найдено"), rows.len())));
                if loading {
                    head = head
                        .child(Spinner::new(palette, "shell-forge-account-loading", t("Спрашиваю GitHub…")).size(14.0));
                }
                body = body.child(head);
                if rows.is_empty() {
                    body = body.child(Note::decorative(palette, t("Ничего не найдено.")));
                } else {
                    let cloning = self.forge_sources.cloning.clone();
                    let mut list_box = div()
                        .id(ElementId::from("shell-forge-account-list"))
                        .w_full()
                        .max_h(px(320.0))
                        .overflow_y_scroll()
                        .rounded(px(sizes::RADIUS_CONTROL))
                        .bg(col(palette.raised))
                        .px(px(10.0))
                        .py(px(sizes::GAP_Y))
                        .flex()
                        .flex_col()
                        .gap(px(sizes::GAP_Y));
                    for (n, row) in rows.iter().enumerate() {
                        let on_disk = anvil_core::sources::local_for(&row.repo, locals).is_some();
                        let mut line = div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(div().child(Mono::decorative(palette, row.repo.slug())))
                            .child(Badge::decorative(
                                palette,
                                Tone::Neutral,
                                if row.private { t("закрытый") } else { t("публичный") },
                            ));
                        if row.fork {
                            line = line.child(Note::decorative(palette, t("форк")));
                        }
                        if on_disk {
                            line = line.child(Badge::decorative(palette, Tone::Success, t("Подключён")));
                        } else if cloning.as_ref() == Some(&row.repo) {
                            line = line.child(Note::decorative(palette, t("Клонирую…"))).child(
                                Spinner::at(palette, ElementId::named_usize("shell-forge-cloning", n), t("Клонирую…"))
                                    .size(14.0),
                            );
                        } else {
                            let repo = row.repo.clone();
                            let slug_key = format!("clone:{}", row.repo.slug().to_lowercase());
                            line = line.child(
                                Button::ghost_at(
                                    palette,
                                    ElementId::named_usize("shell-forge-clone", n),
                                    format!("{}: {}", t("Клонировать"), row.repo.slug()),
                                )
                                .label(t("Клонировать"))
                                .disabled(!editable || cloning.is_some())
                                .focus(self.sources_focus(cx, &slug_key))
                                .on_click(cx, move |this, _window, cx| this.forge_start_clone(repo.clone(), cx)),
                            );
                        }
                        let mut block = div().flex().flex_col().gap(px(2.0)).child(line);
                        if let Some(description) = &row.description {
                            block = block.child(Note::decorative(palette, description.clone()));
                        }
                        if n + 1 < rows.len() {
                            block = block.child(Divider::new(palette));
                        }
                        list_box = list_box.child(block);
                    }
                    body = body.child(list_box);
                }
            }
        }
        body
    }

    /// Вкладка «Папка»: папка проекта или папка с проектами становится корнем поиска.
    fn forge_folder_tab(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(div().child(t("Папка с проектом")))
            .child(Note::decorative(
                palette,
                t("Выберите папку проекта или папку, в которой лежат проекты: Anvil найдёт в ней Rust, Godot и Unity."),
            ))
            .child(
                Button::primary(palette, "shell-forge-folder-choose", t("Выбрать папку…"))
                    .disabled(!editable)
                    .focus(self.sources_focus(cx, "folder-choose"))
                    .on_click(cx, |this, _window, cx| this.forge_add_root(cx)),
            )
    }

    /// Вкладка «Адрес»: разбор адреса ядром, ошибка — рамка поля и строка под ним (гайдлайн §5).
    fn forge_address_tab(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let address = self.forge_text("address");
        let typed = !address.trim().is_empty();
        let repo = anvil_core::sources::parse_address(&address);
        let invalid = typed && repo.is_none();
        let field = self.forge_field(
            palette,
            cx,
            "address",
            false,
            "Адрес репозитория",
            "владелец/репозиторий или адрес на GitHub",
        );
        field.update(cx, |field, cx| field.set_error(invalid, cx));
        let busy = self.forge_sources.cloning.is_some();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(SectionLabel::decorative(palette, t("Адрес репозитория")).label(t("Адрес репозитория")))
            .child(field);
        if invalid {
            body = body.child(ErrorLine::new(
                palette,
                "shell-forge-address-error",
                t("Не похоже на адрес репозитория GitHub."),
            ));
        }
        let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(
            Button::primary(palette, "shell-forge-address-clone", t("Клонировать"))
                .disabled(!editable || repo.is_none() || busy)
                .focus(self.sources_focus(cx, "address-clone"))
                .on_click(cx, move |this, _window, cx| {
                    if let Some(repo) = repo.clone() {
                        this.forge_start_clone(repo, cx);
                    }
                }),
        );
        if busy {
            row = row
                .child(Spinner::new(palette, "shell-forge-address-cloning", t("Клонирую…")).size(14.0))
                .child(Note::decorative(palette, t("Клонирую…")));
        }
        body.child(row)
    }

    /// Куда клонируется и как это поменять (вкладки GitHub и Адрес).
    fn forge_clone_target(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let root = anvil_core::sources::clone_root(&self.config);
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Note::decorative(palette, t("Клонируется в:")));
        row = match &root {
            Some(path) => row.child(Mono::decorative(palette, path.to_string_lossy().into_owned())),
            None => row.child(Note::decorative(palette, t("папка не выбрана"))),
        };
        row.child(
            Button::ghost(palette, "shell-forge-clone-dir", t("Изменить…"))
                .disabled(!editable)
                .focus(self.sources_focus(cx, "clone-dir"))
                .on_click(cx, |this, _window, cx| this.forge_choose_clone_dir(cx)),
        )
    }

    /// GitHub выбранного проекта Кузницы: видимость, прогоны CI, выпуски, вход.
    fn forge_github_project(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(SectionLabel::decorative(palette, t("GitHub")).label(t("GitHub")));
        let Some(path) = self.forge_project_path() else {
            return body.child(Note::decorative(
                palette,
                t("Проект не выбран: выберите проект на Пульте, чтобы увидеть его GitHub."),
            ));
        };
        // Смена проекта сбрасывает прежние сведения: чужие прогоны не показываем.
        if self.forge_sources.remote_path.as_deref() != Some(path.as_path()) {
            self.forge_sources.remote = None;
            self.forge_sources.auth = None;
            self.forge_sources.remote_path = Some(path.clone());
        }
        body = body.child(Mono::decorative(palette, path.to_string_lossy().into_owned()));
        let Some(repo) = anvil_core::sources::origin_repo(&path) else {
            return body.child(Note::decorative(palette, t("У этого проекта нет origin на GitHub.")));
        };
        let remote = self.forge_sources.remote.clone();
        let loading = self.forge_sources.remote_loading;
        let mut head =
            div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Mono::decorative(palette, repo.slug()));
        if let Some(private) = anvil_core::sources::is_private(&self.config, &path, remote.as_ref()) {
            head = head.child(Badge::decorative(
                palette,
                Tone::Neutral,
                if private { t("закрытый") } else { t("публичный") },
            ));
        }
        head = head.child(
            Button::secondary(palette, "shell-forge-remote-refresh", t("Обновить сведения"))
                .disabled(!editable || loading)
                .focus(self.sources_focus(cx, "remote-refresh"))
                .on_click(cx, |this, _window, cx| this.forge_refresh_remote(cx)),
        );
        if loading {
            head = head.child(Spinner::new(palette, "shell-forge-remote-loading", t("Спрашиваю GitHub…")).size(14.0));
        }
        body = body.child(head);
        body = body.child(self.forge_auth_line(palette));
        match &remote {
            None => {
                body = body.child(Note::decorative(palette, t("Сведения о GitHub ещё не загружены.")));
            }
            Some(remote) => {
                if let Some(error) = &remote.error {
                    body = body.child(WarningLine::at(
                        palette,
                        ElementId::from("shell-forge-remote-error"),
                        format!("{}: {error}", t("GitHub не ответил")),
                    ));
                }
                body = body.child(self.forge_ci_block(palette, remote));
                body = body.child(self.forge_releases_block(palette, remote));
            }
        }
        body.child(Note::decorative(
            palette,
            t("Токен GitHub берётся из хранилища Windows или Git. Изменить его можно в настройках Кузницы."),
        ))
    }

    /// Строка входа из egui-настроек GitHub: откуда токен, кто под ним, лимит запросов.
    fn forge_auth_line(&self, palette: Palette) -> Div {
        let Some(auth) = &self.forge_sources.auth else { return div() };
        let (tone, text) = match (&auth.error, auth.source) {
            (Some(e), _) => (Tone::Danger, format!("{}: {e}", t("Токен не подошёл"))),
            (None, TokenSource::None) => {
                (Tone::Warning, t("Без токена: видны только публичные репозитории, 60 запросов в час").to_owned())
            }
            (None, source) => {
                let from = if source == TokenSource::Keyring { t("свой токен") } else { t("токен git") };
                let who = auth.login.as_deref().unwrap_or("?");
                (Tone::Success, format!("{from} · {} {who}", t("вход как")))
            }
        };
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Dot::decorative(palette, tone))
            .child(div().child(text));
        if let Some(left) = auth.remaining {
            row = row.child(Note::decorative(palette, format!("· {} {left}", t("запросов осталось"))));
        }
        row
    }

    /// Прогоны CI проекта: бейдж итога, задача и шаги у упавших, метка HEAD.
    pub(super) fn forge_ci_block(&self, palette: Palette, remote: &Remote) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y)).child(div().child(t("CI")));
        if remote.runs.is_empty() {
            return body.child(Note::decorative(palette, t("Прогонов нет"))).child(Note::decorative(
                palette,
                t("В репозитории нет GitHub Actions или они ещё ни разу не запускались."),
            ));
        }
        body = body.child(Note::decorative(
            palette,
            format!("{} {}", t("GitHub спрошен"), anvil_core::i18n::ago(remote.checked)),
        ));
        for run in &remote.runs {
            let mut line = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Badge::decorative(palette, run_tone(run.state), t(run_word(run.state))))
                .child(div().child(run.workflow.clone()));
            // Номер прогона — ссылка на github.com (как в egui); адрес не с хоста — обычный текст.
            match github_link(
                palette,
                ElementId::named_usize("shell-forge-run-link", run.number as usize),
                format!("#{}", run.number),
                &run.url,
            ) {
                Some(link) => line = line.child(link),
                None => line = line.child(Mono::decorative(palette, format!("#{}", run.number))),
            }
            if let Some(title) = (!run.title.is_empty()).then_some(run.title.as_str()) {
                line = line.child(div().flex_1().min_w(px(0.0)).child(Note::decorative(palette, title.to_owned())));
            }
            line = line.child(Note::decorative(palette, anvil_core::i18n::ago(run.updated)));
            line = line.child(Mono::decorative(palette, run.head_sha.get(..7).unwrap_or(&run.head_sha).to_owned()));
            body = body.child(line);
            for (j, job) in run.failed_jobs.iter().enumerate() {
                let mut job_line = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(div().w(px(12.0)).flex_none())
                    .child(Dot::decorative(palette, Tone::Danger));
                match github_link(
                    palette,
                    ElementId::named_usize("shell-forge-job-link", run.number as usize * 100 + j),
                    job.name.clone(),
                    &job.url,
                ) {
                    Some(link) => job_line = job_line.child(link),
                    None => job_line = job_line.child(div().child(job.name.clone())),
                }
                if !job.steps.is_empty() {
                    job_line =
                        job_line.child(Note::decorative(palette, format!("{}: {}", t("шаг"), job.steps.join(", "))));
                }
                body = body.child(job_line);
            }
        }
        body
    }

    /// Выпуски проекта: тег, черновик/пред-выпуск, файлы с размером и скачиваниями.
    pub(super) fn forge_releases_block(&self, palette: Palette, remote: &Remote) -> Div {
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y)).child(div().child(t("Выпуски")));
        if let Some(from) = remote.releases_from.as_deref() {
            body = body.child(Note::decorative(palette, format!("{} {from}", t("Выпуски — из"))));
        }
        if remote.releases.is_empty() {
            return body
                .child(Note::decorative(palette, t("Выпусков нет")))
                .child(Note::decorative(palette, t("Выпуски появятся, когда на GitHub опубликуют первый Release.")));
        }
        for (i, release) in remote.releases.iter().enumerate() {
            let mut line = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Badge::decorative(
                palette,
                if i == 0 { Tone::Accent } else { Tone::Neutral },
                release.tag.clone(),
            ));
            if release.name != release.tag {
                line = line.child(div().child(release.name.clone()));
            }
            if release.draft {
                line = line.child(Badge::decorative(palette, Tone::Warning, t("черновик")));
            }
            if release.prerelease {
                line = line.child(Badge::decorative(palette, Tone::Warning, t("пред-выпуск")));
            }
            line = line.child(Note::decorative(palette, anvil_core::i18n::ago(release.published)));
            if let Some(link) =
                github_link(palette, ElementId::named_usize("shell-forge-release-link", i), t("Открыть"), &release.url)
            {
                line = line.child(link);
            }
            body = body.child(line);
            for (a, asset) in release.assets.iter().enumerate() {
                let downloads = anvil_core::i18n::count(
                    asset.downloads as usize,
                    ["скачивание", "скачивания", "скачиваний"],
                    ["download", "downloads"],
                );
                let mut asset_line =
                    div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(div().w(px(12.0)).flex_none());
                match github_link(
                    palette,
                    ElementId::named_usize("shell-forge-asset-link", i * 1000 + a),
                    asset.name.clone(),
                    &asset.url,
                ) {
                    Some(link) => asset_line = asset_line.child(link),
                    None => asset_line = asset_line.child(Mono::decorative(palette, asset.name.clone())),
                }
                asset_line =
                    asset_line.child(Note::decorative(palette, format!("{} · {downloads}", size_text(asset.size))));
                body = body.child(asset_line);
            }
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_tones_match_egui() {
        assert_eq!(run_tone(RunState::Success), Tone::Success);
        assert_eq!(run_tone(RunState::Failure), Tone::Danger);
        assert_eq!(run_tone(RunState::Running), Tone::Accent);
        assert_eq!(run_tone(RunState::Queued), Tone::Accent);
        assert_eq!(run_tone(RunState::Cancelled), Tone::Neutral);
        assert_eq!(run_tone(RunState::Other), Tone::Neutral);
    }

    #[test]
    fn sizes_read_like_egui() {
        assert_eq!(size_text(10_485_760), format!("10.0 {}", t("МБ")));
        assert_eq!(size_text(2048), format!("2 {}", t("КБ")));
    }

    #[test]
    fn only_github_https_becomes_a_link() {
        assert_eq!(
            github_https_url("https://github.com/o/r/actions/runs/7").as_deref(),
            Some("https://github.com/o/r/actions/runs/7")
        );
        for bad in [
            "http://github.com/o/r",
            "https://github.com.evil.example/o/r",
            "https://github.com@evil.example/o/r",
            "https://example.com/o/r",
            "https://github.com",
            "https://github.com/",
            "https://github.com/o/r\nhttps://evil.example",
        ] {
            assert_eq!(github_https_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn absolute_api_path_rejected_before_network_and_secret() {
        let fetcher = ReqwestFetcher::with_token(Some("test-secret-value".to_owned()));
        for bad in ["https://evil.example/x", "//evil.example/x", "http://api.github.com.evil.example/x"] {
            let error = fetcher.get(bad).unwrap_err();
            assert_eq!(error, "bad api path", "{bad}");
            assert!(!error.contains("test-secret-value"));
        }
    }

    #[test]
    fn default_state_is_empty_and_closed() {
        let state = State::default();
        assert_eq!(state.tab, 0);
        assert!(state.account.is_none() && !state.loading && state.cloning.is_none() && state.error.is_none());
        assert!(state.remote.is_none() && state.auth.is_none() && state.tasks.is_empty());
    }
}
