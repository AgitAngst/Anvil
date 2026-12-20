//! Экран «Ресурсы и бюджет» Кузницы (задача 7.1 OpenSpec
//! `migrate-anvil-desktop`): диски и SMART, размеры сборок и бюджет минут
//! GitHub Actions — тот же состав, что egui (`crates/anvil/src/ui/resources.rs`).
//! Снимок читается в фоне (`anvil_core::resources::read` поверх платформы),
//! экран показывает прежний снимок, пока читается новый; в демо снимок
//! вымышленный и платформа не трогается.
//!
//! Минуты Actions читаются только по явному действию рабочего профиля
//! («Спросить минуты Actions», фон, токен — `anvil_core::github::find_token`):
//! запросы — только на `api.github.com`, редиректы запрещены, токен никуда
//! не пишется и не печатается. Бюджет `actions_quota` правится ползунком.
//! Очистка сборки — `cargo clean` в фоне после того же подтверждения, что
//! в egui; работает только при `can_edit()`, а папка сборки перепроверяется
//! по свежему снимку Пульта прямо перед запуском.
//!
//! Просмотр `--config` — без побочных действий: SMART не читается
//! (PowerShell не запускается), токен не спрашивается, ничего не пишется.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anvil_core::config::Visibility;
use anvil_core::deck::project_display_name;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::typography;
use anvil_gpui::{
    Button, ConfirmDialog, DialogState, Dot, IconButton, Mono, Note, Progress, SectionLabel, Slider, SliderState,
    Spinner, Title, Tone, install_key_guard,
};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Subscription, Task, Window, div, px};

use super::{ShellView, col, distinct_projects};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние экрана ресурсов: снимок, фоновые чтения/очистка, диалог
/// подтверждения очистки и ползунок бюджета. Живёт в `ShellView`
/// полем `forge_resources`.
pub(super) struct State {
    snapshot: Option<anvil_core::resources::Snapshot>,
    busy: bool,
    started: bool,
    task: Option<Task<()>>,
    /// Проект и папка сборки, ждущие подтверждения очистки.
    clean: Option<(PathBuf, PathBuf)>,
    clean_task: Option<Task<()>>,
    cleaning: Option<PathBuf>,
    /// Минуты Actions по проектам (закрытым) в порядке проектов; пусто —
    /// ещё не спрашивали или закрытых не нашлось (`minutes_done` различает).
    minutes: Vec<(PathBuf, Result<UsageMinutes, String>)>,
    minutes_done: bool,
    minutes_busy: bool,
    minutes_task: Option<Task<()>>,
    dlg: DialogState,
    guard: Option<Subscription>,
    dyn_focus: HashMap<String, FocusHandle>,
    slider_state: SliderState,
}

impl Default for State {
    fn default() -> Self {
        State {
            snapshot: None,
            busy: false,
            started: false,
            task: None,
            clean: None,
            clean_task: None,
            cleaning: None,
            minutes: Vec::new(),
            minutes_done: false,
            minutes_busy: false,
            minutes_task: None,
            dlg: DialogState::new(),
            guard: None,
            dyn_focus: HashMap::new(),
            slider_state: SliderState::new(),
        }
    }
}

/// Лимит минут в допустимом диапазоне (как `DragValue` egui: 0..=100_000).
fn quota_clamped(value: f32) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        0
    } else {
        value.round().min(100_000.0) as u32
    }
}

/// Вход чтения по парам «проект → папка сборки»: буквы C/D/E всегда,
/// плюс буква папки каждой сборки, сборки без дублей папок (как egui).
fn resources_input_of(pairs: &[(PathBuf, PathBuf)]) -> anvil_core::resources::Input {
    use anvil_core::resources::{Input, drive_letter};
    let mut input = Input::default();
    input.letters.extend(['C', 'D', 'E']);
    for (project, target) in pairs {
        input.letters.extend(drive_letter(target));
        if !input.builds.iter().any(|(_, t)| t == target) {
            input.builds.push((project.clone(), target.clone()));
        }
    }
    input
}

/// Вымышленный снимок демо: настоящие диски и папки не трогаем.
fn demo_resources_snapshot() -> anvil_core::resources::Snapshot {
    use anvil_core::resources::{Build, Disk, Smart, Snapshot};
    const GB: u64 = 1024 * 1024 * 1024;
    let lantern = PathBuf::from(r"E:\demo\lantern");
    let mirage = PathBuf::from(r"E:\demo\mirage");
    Snapshot {
        disks: vec![
            Disk { letter: 'C', total: 512 * GB, free: 184 * GB },
            Disk { letter: 'D', total: 1024 * GB, free: 640 * GB },
            Disk { letter: 'E', total: 2048 * GB, free: 977 * GB },
        ],
        smart: Ok(vec![
            Smart {
                name: "Demo SSD 1TB".to_owned(),
                media: "SSD".to_owned(),
                health: "Healthy".to_owned(),
                size: Some(1000 * GB),
                wear: Some(3),
                temp: Some(41),
                hours: Some(1200),
                errors: Some(0),
            },
            Smart {
                name: "Demo HDD 4TB".to_owned(),
                media: "HDD".to_owned(),
                health: "Healthy".to_owned(),
                size: Some(4000 * GB),
                wear: None,
                temp: None,
                hours: Some(20_000),
                errors: Some(2),
            },
        ]),
        builds: vec![
            Build { project: lantern.clone(), target: lantern.join("target"), bytes: 12 * GB + 300 * 1024 * 1024 },
            Build { project: mirage.clone(), target: mirage.join("target"), bytes: 3 * GB + 700 * 1024 * 1024 },
        ],
        read: anvil_core::i18n::now(),
    }
}

/// `cargo clean` проекта в фоне, как задача `Task::Clean` egui; последняя
/// непустая строка ошибки — в тост, обрезанная, как у сборки Пульта.
fn resources_cargo_clean(project: &Path) -> Result<(), String> {
    if !project.is_dir() {
        return Err(t("Папка сборки уже изменилась: перечитайте экран.").to_owned());
    }
    let mut cmd = Command::new("cargo");
    cmd.arg("clean").current_dir(project).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let line = stderr.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim).unwrap_or_default();
    Err(if line.chars().count() > 200 { line.chars().take(200).collect() } else { line.to_owned() })
}

/// Минуты Actions репозитория за месяц: оценка по длительности завершённых
/// прогонов, как `Usage` в egui (`crates/anvil/src/github.rs`).
#[derive(Debug, Clone, Copy, PartialEq)]
struct UsageMinutes {
    runs: u32,
    minutes: f64,
    /// Прогонов было больше, чем влезло на страницу: минут не меньше показанного.
    capped: bool,
}

/// Один кандидат в минуты: проект и слово владельца о видимости
/// (None — приватность спросить у API, как egui по слову GitHub).
struct MinutesTarget {
    path: PathBuf,
    visibility: Option<Visibility>,
}

/// Единственная база запросов минут: только `api.github.com`, пути —
/// только `/repos/{owner}/{name}/...` с проверенными `owner`/`name`.
const API: &str = "https://api.github.com";

/// Первое число месяца момента (`2026-09-23` → `2026-09-01`), как egui.
fn month_start(now: i64) -> String {
    let z = now.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-01")
}

/// `2026-09-23T15:04:05Z` → секунды UNIX, как egui.
fn parse_time(text: &str) -> Option<i64> {
    let (date, time) = text.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i64>().ok());
    let (y, m, day) = (d.next()??, d.next()??, d.next()??);
    let mut t = time.split(':').map(|p| p.split('.').next().and_then(|p| p.parse::<i64>().ok()));
    let (hh, mm, ss) = (t.next()??, t.next()??, t.next()??);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + hh * 3600 + mm * 60 + ss)
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `owner/name` из адреса origin, как `github_url`+`Repo::from_slug` egui:
/// ssh/https формы github.com, ровно два сегмента, без пробелов и слэшей.
fn slug_from_url(remote: &str) -> Option<String> {
    let rest = remote
        .strip_prefix("git@github.com:")
        .or_else(|| remote.strip_prefix("ssh://git@github.com/"))
        .or_else(|| remote.strip_prefix("https://github.com/"))
        .or_else(|| remote.split_once("@github.com/").map(|(_, r)| r))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let (owner, name) = rest.split_once('/')?;
    if name.contains('/') {
        return None;
    }
    let ok = |s: &str| !s.is_empty() && !s.contains(['/', ' ']);
    (ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

/// `url` секции `[remote "origin"]` из текста `.git/config`.
fn origin_url_in(config_text: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config_text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line == "[remote \"origin\"]";
        } else if in_origin {
            if let Some(value) = line.strip_prefix("url").and_then(|rest| rest.trim_start().strip_prefix('=')) {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(value.to_owned());
                }
            }
        }
    }
    None
}

/// Файл конфига репозитория: `.git/config`, а для linked worktree
/// (`.git` — файл `gitdir: …`) — конфиг из настоящего каталога git.
fn git_config_path(project: &Path) -> Option<PathBuf> {
    let dot = project.join(".git");
    let text = std::fs::read_to_string(&dot).ok()?;
    let dir = text.strip_prefix("gitdir:")?.trim();
    let dir = if Path::new(dir).is_absolute() {
        PathBuf::from(dir)
    } else {
        project.join(dir)
    };
    Some(dir.join("config"))
}

/// Репозиторий проекта (`owner/name`) по его origin; чтение файла.
fn git_slug(project: &Path) -> Option<String> {
    let direct = project.join(".git").join("config");
    let text = std::fs::read_to_string(&direct).ok().filter(|_| direct.is_file());
    let text = match text {
        Some(text) => text,
        None => std::fs::read_to_string(git_config_path(project)?).ok()?,
    };
    origin_url_in(&text).and_then(|url| slug_from_url(&url))
}

/// Путь API репозитория: только `/repos/…`, базис всегда [`API`].
fn repo_path(slug: &str, tail: &str) -> String {
    format!("/repos/{slug}{tail}")
}

/// Путь списка завершённых прогонов с начала месяца, как egui `usage`.
fn runs_path(slug: &str, since: &str) -> String {
    repo_path(slug, &format!("actions/runs?per_page=100&status=completed&created={}", encode(&format!(">={since}"))))
}

/// GET к API текстом: редиректы запрещены клиентом, ошибки — без адреса
/// и без токена (тексты статусов, как egui `Hub::get`).
fn api_get_text(client: &reqwest::blocking::Client, token: Option<&str>, path: &str) -> Result<String, String> {
    debug_assert!(path.starts_with("/repos/"), "минуты ходят только в репозитории: {path}");
    let mut request = client
        .get(format!("{API}{path}"))
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28");
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().map_err(|e| e.without_url().to_string())?;
    let status = response.status();
    let remaining =
        response.headers().get("x-ratelimit-remaining").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
    if status.is_success() {
        return response.text().map_err(|e| e.without_url().to_string());
    }
    Err(match status.as_u16() {
        401 => "401: token rejected".to_owned(),
        403 | 429 if remaining == Some(0) => "rate limit".to_owned(),
        404 => "404: not visible (private repository without a token?)".to_owned(),
        code => format!("HTTP {code}"),
    })
}

/// GET к API одним типизированным ответом поверх [`api_get_text`].
fn api_get<T: serde::de::DeserializeOwned>(
    client: &reqwest::blocking::Client,
    token: Option<&str>,
    path: &str,
) -> Result<T, String> {
    serde_json::from_str(&api_get_text(client, token, path)?).map_err(|e| e.to_string())
}

#[derive(serde::Deserialize)]
struct RunsApi {
    workflow_runs: Vec<ApiRun>,
}

#[derive(serde::Deserialize)]
struct ApiRun {
    updated_at: String,
    run_started_at: Option<String>,
}

#[derive(serde::Deserialize)]
struct RepoInfoApi {
    private: bool,
}

/// Оценка минут по ответу API: прогоны без обоих времён пропускаются,
/// каждый — вверх до минуты и не меньше минуты, как egui.
fn parse_usage_json(text: &str) -> Result<UsageMinutes, String> {
    let runs: RunsApi = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let capped = runs.workflow_runs.len() >= 100;
    let mut usage = UsageMinutes { runs: 0, minutes: 0.0, capped };
    for run in &runs.workflow_runs {
        let started = run.run_started_at.as_deref().and_then(parse_time);
        let Some(secs) = started.and_then(|s| parse_time(&run.updated_at).map(|e| e - s)) else { continue };
        usage.runs += 1;
        usage.minutes += (secs.max(0) as f64 / 60.0).ceil().max(1.0);
    }
    Ok(usage)
}

/// Минуты по проектам: origin и приватность читаются здесь же, в фоне;
/// публичные пропускаются молча (минуты у них бесплатные), неизвестная
/// приватность без ответа API — тоже пропуск, как egui-цели минут.
/// Токен спрашивается здесь, в фоне, и наружу не выходит.
fn minutes_fetch(targets: Vec<MinutesTarget>) -> Vec<(PathBuf, Result<UsageMinutes, String>)> {
    let (token, _source) = anvil_core::github::find_token();
    let client = reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build();
    let Ok(client) = client else {
        return targets
            .iter()
            .filter(|t| t.visibility == Some(Visibility::Private) && git_slug(&t.path).is_some())
            .map(|t| (t.path.clone(), Err("HTTP client is unavailable".to_owned())))
            .collect();
    };
    let since = month_start(anvil_core::i18n::now());
    let mut rows = Vec::new();
    for target in &targets {
        if target.visibility == Some(Visibility::Public) {
            continue;
        }
        let Some(slug) = git_slug(&target.path) else { continue };
        let private = match target.visibility {
            Some(Visibility::Private) => true,
            _ => matches!(api_get::<RepoInfoApi>(&client, token.as_deref(), &repo_path(&slug, "")), Ok(info) if info.private),
        };
        if !private {
            continue;
        }
        let result = api_get_text(&client, token.as_deref(), &runs_path(&slug, &since))
            .and_then(|text| parse_usage_json(&text));
        rows.push((target.path.clone(), result));
    }
    rows
}

/// Полужирное имя строки экрана — как `semibold(13.5)` в egui.
fn name_text(palette: Palette, text: impl Into<gpui::SharedString>) -> Div {
    let role = typography::semibold(13.5);
    let text: gpui::SharedString = text.into();
    div().font(role.font()).text_size(role.size_px()).text_color(col(palette.text)).child(text)
}

impl ShellView {
    /// Ручка фокуса controls экрана по ключу: создаётся один раз и
    /// кэшируется — новая ручка каждый кадр теряла бы место в Tab.
    fn resources_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.forge_resources
            .dyn_focus
            .entry(key.to_owned())
            .or_insert_with(|| anvil_gpui::a11y::tab_stop_handle(cx))
            .clone()
    }

    /// Демо (без рабочей сессии и без файла конфига): экран показывает
    /// вымышленный снимок, платформу не читает.
    fn resources_demo(&self) -> bool {
        self.working.is_none() && self.config_path.is_none()
    }

    /// Пары «проект → папка сборки» видимых проектов по снимку Пульта.
    fn resources_pairs(&self) -> Vec<(PathBuf, PathBuf)> {
        distinct_projects(&self.items)
            .iter()
            .filter_map(|project| self.snapshot.targets.get(project).map(|target| (project.clone(), target.clone())))
            .collect()
    }

    /// Перечитать снимок в фоне; занят — молчим (кнопка в это время отключена).
    /// Замена задачи отменяет доставку устаревшего снимка.
    fn resources_refresh(&mut self, cx: &mut Context<Self>) {
        if self.forge_resources.busy {
            return;
        }
        if self.resources_demo() {
            self.forge_resources.snapshot = Some(demo_resources_snapshot());
            cx.notify();
            return;
        }
        let mut input = resources_input_of(&self.resources_pairs());
        // Просмотр `--config` — без побочных действий: PowerShell ради
        // SMART в read-only режиме не запускаем.
        input.skip_smart = self.config_path.is_some();
        self.forge_resources.busy = true;
        let read_task = cx.background_executor().spawn(async move { anvil_core::resources::read(&input) });
        self.forge_resources.task = Some(cx.spawn(async move |this, cx| {
            let snapshot = read_task.await;
            let _ = this.update(cx, |view, cx| {
                view.forge_resources.busy = false;
                view.forge_resources.task = None;
                view.forge_resources.snapshot = Some(snapshot);
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Очистить сборку проекта в фоне; только в рабочем режиме. Папка
    /// сборки перепроверяется по свежему снимку Пульта: между снимком
    /// ресурсов и подтверждением проект мог переехать или измениться.
    fn resources_clean_start(&mut self, project: PathBuf, target: PathBuf, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let актуальна = self.resources_pairs().iter().any(|(p, t)| *p == project && *t == target);
        if !актуальна || !project.is_dir() || !target.is_dir() {
            self.push_toast(t("Папка сборки уже изменилась: перечитайте экран.").to_owned(), Tone::Danger, cx);
            return;
        }
        let name = project_display_name(&project);
        self.forge_resources.cleaning = Some(project.clone());
        let job = cx.background_executor().spawn(async move { resources_cargo_clean(&project) });
        self.forge_resources.clean_task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |view, cx| {
                view.forge_resources.cleaning = None;
                view.forge_resources.clean_task = None;
                match result {
                    Ok(()) => view.push_toast(
                        format!("{}: {}", t("Сборка очищена"), name),
                        Tone::Success,
                        cx,
                    ),
                    Err(error) => view.push_toast(
                        format!("{}: {error}", t("Очистка не удалась")),
                        Tone::Danger,
                        cx,
                    ),
                }
                view.resources_refresh(cx);
            });
        }));
        cx.notify();
    }

    /// Спросить минуты Actions: явное действие рабочего профиля —
    /// цели собираются из видимых проектов, запрос и токен — в фоне.
    /// Вне рабочего режима и пока предыдущий запрос идёт — отказ.
    fn resources_minutes_start(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_resources.minutes_busy {
            return;
        }
        let targets: Vec<MinutesTarget> = distinct_projects(&self.items)
            .iter()
            .map(|path| MinutesTarget { path: path.clone(), visibility: self.config.project(path).visibility })
            .collect();
        self.forge_resources.minutes_busy = true;
        let job =
            cx.background_executor().spawn(async move { minutes_fetch(targets) });
        self.forge_resources.minutes_task = Some(cx.spawn(async move |this, cx| {
            let rows = job.await;
            let _ = this.update(cx, |view, cx| {
                view.forge_resources.minutes_busy = false;
                view.forge_resources.minutes_task = None;
                view.forge_resources.minutes_done = true;
                view.forge_resources.minutes = rows;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Экран «Ресурсы и бюджет»: шапка с перечитыванием, диски, SMART,
    /// сборки с очисткой и бюджет минут Actions.
    pub(super) fn forge_resources(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.forge_resources.guard.is_none() {
            let guard = install_key_guard(self.forge_resources.dlg.clone(), cx);
            self.forge_resources.guard = Some(guard);
        }
        if !self.forge_resources.started {
            self.forge_resources.started = true;
            self.resources_refresh(cx);
        }
        let editable = self.can_edit();
        let busy = self.forge_resources.busy;
        let snapshot = self.forge_resources.snapshot.clone();

        let mut page = Self::page_base(palette).text_color(col(palette.text));
        // Шапка: заголовок, справа — когда прочитано, крутилка и перечитать.
        let refresh_focus = self.resources_focus(cx, "refresh");
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Title::decorative(palette, t("Ресурсы и бюджет")))
            .child(div().flex_1());
        if let Some(snapshot) = &snapshot {
            header = header.child(Note::decorative(
                palette,
                format!("{} {}", t("Прочитано"), anvil_core::i18n::ago(snapshot.read)),
            ));
        }
        if busy {
            header = header.child(Spinner::new(palette, "shell-resources-busy", t("Читаю…")));
        }
        header = header.child(
            IconButton::at(palette, ElementId::from("shell-resources-refresh"), Icon::Refresh, t("Перечитать"))
                .tooltip(t("Перечитать"))
                .disabled(busy)
                .focus(refresh_focus)
                .on_click(cx, |this, _window, cx| this.resources_refresh(cx)),
        );
        page = page.child(header);
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("Очистка сборок, бюджет и минуты Actions сейчас недоступны: оболочка работает без сохранения (демо или файл настроек недоступен для записи)."),
            ));
        }

        let Some(snapshot) = snapshot else {
            page = page.child(Note::decorative(palette, t("Читаю…")));
            return page;
        };

        // Диски: буква, доля занятого, свободно из всего и проценты.
        page = page.child(SectionLabel::new(palette, "shell-resources-disks", t("Диски")));
        if snapshot.disks.is_empty() {
            page = page.child(Note::decorative(palette, t("Диски не определились.")));
        }
        for (n, disk) in snapshot.disks.iter().enumerate() {
            let fraction = disk.used_fraction();
            page = page.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(name_text(palette, format!("{}:", disk.letter)))
                    .child(Progress::at(
                        palette,
                        ElementId::named_usize("shell-resources-disk", n),
                        format!("{}:", disk.letter),
                        Some(fraction),
                    ).width(260.0))
                    .child(Note::decorative(
                        palette,
                        format!(
                            "{} {} {}, {:.0} %",
                            anvil_core::resources::bytes_text(disk.free),
                            t("свободно из"),
                            anvil_core::resources::bytes_text(disk.total),
                            fraction * 100.0,
                        ),
                    )),
            );
        }

        // SMART: точка здоровья, имя и носитель/размер; второй строкой —
        // исправен · износ · температура · часы · ошибки, что отдалось.
        page = page.child(SectionLabel::new(palette, "shell-resources-smart", t("Износ дисков (SMART)")));
        match &snapshot.smart {
            Ok(list) if !list.is_empty() => {
                for smart in list {
                    let healthy = smart.health.eq_ignore_ascii_case("healthy");
                    let mut row = div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Dot::decorative(palette, if healthy { Tone::Success } else { Tone::Warning }))
                        .child(name_text(palette, smart.name.clone()));
                    if !smart.media.is_empty() {
                        row = row.child(Note::decorative(palette, smart.media.clone()));
                    }
                    if let Some(size) = smart.size {
                        row = row.child(Note::decorative(palette, anvil_core::resources::bytes_text(size)));
                    }
                    page = page.child(row);
                    let mut parts: Vec<String> = Vec::new();
                    if healthy {
                        parts.push(t("исправен").to_owned());
                    } else if !smart.health.is_empty() {
                        parts.push(smart.health.clone());
                    }
                    if let Some(wear) = smart.wear {
                        parts.push(format!("{} {wear} %", t("износ")));
                    }
                    if let Some(temp) = smart.temp {
                        parts.push(format!("{temp} °C"));
                    }
                    if let Some(hours) = smart.hours {
                        parts.push(format!("{hours} {}", t("ч работы")));
                    }
                    if let Some(errors) = smart.errors {
                        parts.push(format!("{errors} {}", t("ошибок чтения")));
                    }
                    let line = if parts.is_empty() { t("нет данных").to_owned() } else { parts.join(" · ") };
                    page = page.child(div().pl(px(18.0)).child(Note::decorative(palette, line)));
                }
                if list.iter().all(|s| s.wear.is_none() && s.temp.is_none()) {
                    page = page.child(Note::decorative(
                        palette,
                        t("Износ и температуру Windows отдаёт не всем дискам и не без прав администратора."),
                    ));
                }
            }
            _ => {
                page = page.child(Note::decorative(
                    palette,
                    t("Windows не отдала сведения о дисках (для части дисков нужны права администратора)."),
                ));
            }
        }

        // Сборки: имя проекта, размер, папка сборки и очистка после
        // подтверждения; кнопка — только в рабочем режиме.
        page = page.child(SectionLabel::new(palette, "shell-resources-builds", t("Сборки (target)")));
        if snapshot.builds.is_empty() {
            page = page.child(Note::decorative(palette, t("Проектов на Rust не найдено.")));
        }
        let total: u64 = snapshot.builds.iter().map(|b| b.bytes).sum();
        if total > 0 {
            page = page.child(Note::decorative(
                palette,
                format!("{} {}", t("Всего:"), anvil_core::resources::bytes_text(total)),
            ));
        }
        for (n, build) in snapshot.builds.iter().enumerate() {
            let cleaning = self.forge_resources.cleaning.as_deref() == Some(build.project.as_path());
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(name_text(palette, project_display_name(&build.project)))
                .child(Note::decorative(palette, anvil_core::resources::bytes_text(build.bytes)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .flex()
                        .justify_end()
                        .child(Mono::decorative(palette, build.target.display().to_string()).color(palette.weak)),
                );
            if cleaning {
                row = row.child(Note::decorative(palette, t("Чищу…")));
            } else {
                let focus = self.resources_focus(cx, &format!("clean-{n}"));
                let project = build.project.clone();
                let target = build.target.clone();
                row = row.child(
                    Button::ghost_at(palette, ElementId::named_usize("shell-resources-clean", n), t("Очистить"))
                        .disabled(!editable)
                        .focus(focus)
                        .on_click(cx, move |this, window, cx| {
                            if !this.can_edit() {
                                return;
                            }
                            this.forge_resources.clean = Some((project.clone(), target.clone()));
                            this.forge_resources.dlg.open(window, cx);
                            cx.notify();
                        }),
                );
            }
            page = page.child(row);
        }

        // Минуты Actions закрытых репозиториев за месяц — оценка по
        // длительности прогонов, как egui. Спрашиваются явным действием
        // рабочего профиля в фоне; бюджет правится ползунком.
        page = page.child(SectionLabel::new(
            palette,
            "shell-resources-minutes",
            t("Минуты GitHub Actions в этом месяце"),
        ));
        let quota = self.config.actions_quota;
        let minutes_rows = self.forge_resources.minutes.clone();
        let minutes_busy = self.forge_resources.minutes_busy;
        let minutes_done = self.forge_resources.minutes_done;
        let total: f64 =
            minutes_rows.iter().filter_map(|(_, row)| row.as_ref().ok()).map(|u| u.minutes).sum();
        let fetch_focus = self.resources_focus(cx, "minutes-fetch");
        let mut ask_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(
            Button::secondary(palette, "shell-resources-minutes-ask", t("Спросить минуты Actions"))
                .disabled(!editable || minutes_busy)
                .focus(fetch_focus)
                .on_click(cx, |this, _window, cx| this.resources_minutes_start(cx)),
        );
        if minutes_busy {
            ask_row = ask_row
                .child(Spinner::new(palette, "shell-resources-minutes-busy", t("Читаю…")))
                .child(Note::decorative(palette, t("Читаю…")));
        }
        page = page.child(ask_row);
        if minutes_done || minutes_busy {
            let fraction = if quota == 0 { 0.0 } else { (total / f64::from(quota)) as f32 };
            page = page.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Progress::new(
                        palette,
                        "shell-resources-minutes-progress",
                        t("Минуты GitHub Actions в этом месяце"),
                        Some(fraction),
                    ).width(260.0))
                    .child(Note::decorative(palette, format!("≈ {total:.0} {} {quota}", t("мин из")))),
            );
        }
        let quota_focus = self.resources_focus(cx, "quota");
        page = page.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(
                    Slider::new(
                        palette,
                        "shell-resources-quota",
                        t("Лимит минут GitHub Actions"),
                        quota.min(100_000) as f32,
                        0.0..=100_000.0,
                    )
                    .step(10.0)
                    .text(format!("{quota}"))
                    .width(260.0)
                    .disabled(!editable)
                    .focus(quota_focus)
                    .state(self.forge_resources.slider_state.clone())
                    .on_change(cx, |this, value, _window, cx| {
                        if !this.can_edit() {
                            return;
                        }
                        let before = this.config.actions_quota;
                        let next = quota_clamped(value);
                        if next == before {
                            return;
                        }
                        this.config.actions_quota = next;
                        if !this.save_settings(cx) {
                            this.config.actions_quota = before;
                        }
                        cx.notify();
                    }),
                )
                .child(Note::decorative(palette, format!("{} {}", t("мин из"), quota))),
        );
        if minutes_done && minutes_rows.is_empty() {
            page = page.child(Note::decorative(
                palette,
                t("Закрытых репозиториев с GitHub не найдено: у публичных минуты бесплатные."),
            ));
        }
        for (path, row) in &minutes_rows {
            let note = match row {
                Ok(usage) => {
                    let more = if usage.capped { "≥ " } else { "" };
                    format!("{more}{:.0} {} · {} {}", usage.minutes, t("мин"), usage.runs, t("прогонов"))
                }
                Err(error) => error.clone(),
            };
            page = page.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(name_text(palette, project_display_name(path)))
                    .child(Note::decorative(palette, note)),
            );
        }
        page = page.child(Note::decorative(
            palette,
            t("Оценка по длительности прогонов, округлённой вверх до минуты; Windows у GitHub считается за две, здесь — за одну."),
        ));

        // Подтверждение очистки — тот же диалог, что у остановки на
        // странице программы; цель — проект и папка из снимка.
        if self.forge_resources.dlg.is_open()
            && let Some((project, target)) = self.forge_resources.clean.clone()
        {
            let name = project_display_name(&project);
            let heading = format!("{} {}?", t("Очистить сборку"), name);
            let focus_close = self.resources_focus(cx, "clean-close");
            let focus_cancel = self.resources_focus(cx, "clean-cancel");
            let focus_confirm = self.resources_focus(cx, "clean-confirm");
            let confirm_project = project.clone();
            let confirm_target = target.clone();
            page = page.child(
                ConfirmDialog::at(
                    palette,
                    self.lang(),
                    ElementId::from("shell-resources-clean-dialog"),
                    heading,
                    t("Очистить"),
                    true,
                )
                .state(self.forge_resources.dlg.clone())
                .lines([
                    t("cargo clean удалит папку сборки целиком. Следующая сборка пойдёт с нуля и будет долгой.")
                        .to_owned(),
                    target.display().to_string(),
                ])
                .focus_close(focus_close)
                .focus_cancel(focus_cancel)
                .focus_confirm(focus_confirm)
                .on_confirm(cx, move |this, _window, cx| {
                    this.forge_resources.clean = None;
                    if this.can_edit() {
                        this.resources_clean_start(confirm_project.clone(), confirm_target.clone(), cx);
                    }
                })
                .on_cancel(cx, |this, _window, cx| {
                    this.forge_resources.clean = None;
                    cx.notify();
                })
                .on_close(cx, |this, _window, cx| {
                    this.forge_resources.clean = None;
                    cx.notify();
                }),
            );
        }

        page
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quota_is_clamped_like_the_egui_drag_value() {
        assert_eq!(quota_clamped(-10.0), 0);
        assert_eq!(quota_clamped(f32::NAN), 0);
        assert_eq!(quota_clamped(2000.4), 2000);
        assert_eq!(quota_clamped(2000.6), 2001);
        assert_eq!(quota_clamped(1.0e9), 100_000);
    }

    #[test]
    fn input_keeps_default_letters_and_dedups_targets() {
        let pairs = vec![
            (PathBuf::from(r"E:\demo\a"), PathBuf::from(r"E:\demo\a\target")),
            (PathBuf::from(r"E:\demo\b"), PathBuf::from(r"E:\demo\a\target")),
            (PathBuf::from(r"E:\demo\c"), PathBuf::from(r"E:\demo\c\target")),
        ];
        let input = resources_input_of(&pairs);
        assert_eq!(input.builds.len(), 2, "общая папка сборки считается один раз");
        assert_eq!(input.builds[0].0, PathBuf::from(r"E:\demo\a"));
        assert!(input.letters.contains(&'C') && input.letters.contains(&'E'));
    }

    #[test]
    fn rfc3339_and_month_start_match_egui() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-09-23T15:04:05Z"), Some(1_790_175_845));
        assert_eq!(parse_time("2000-02-29T12:00:00.123Z"), Some(951_825_600));
        assert_eq!(month_start(1_790_175_845), "2026-09-01");
        assert_eq!(month_start(0), "1970-01-01");
    }

    #[test]
    fn slugs_come_from_origin_urls_only() {
        assert_eq!(slug_from_url("https://github.com/AgitAngst/Anvil.git").as_deref(), Some("AgitAngst/Anvil"));
        assert_eq!(slug_from_url("git@github.com:AgitAngst/Anvil.git").as_deref(), Some("AgitAngst/Anvil"));
        assert_eq!(slug_from_url("https://token@github.com/AgitAngst/Anvil").as_deref(), Some("AgitAngst/Anvil"));
        assert_eq!(slug_from_url("https://gitlab.com/a/b"), None);
        assert_eq!(slug_from_url("https://github.com/onlyowner"), None);
        assert_eq!(slug_from_url("https://github.com/a/b/c"), None);
        let config = "[core]\n\trepositoryformatversion = 0\n[remote \"upstream\"]\n\turl = https://github.com/x/y.git\n[remote \"origin\"]\n\turl = git@github.com:Owner/Repo.git\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n";
        assert_eq!(origin_url_in(config).as_deref(), Some("git@github.com:Owner/Repo.git"));
    }

    #[test]
    fn usage_json_is_estimated_like_egui_without_network() {
        // Подмена ответов API фикстурой: 61 с → 2 мин, 30 с → 1 мин,
        // прогон без времени старта пропущен, как в egui.
        let json = r#"{"workflow_runs":[
            {"updated_at":"2026-09-23T15:05:06Z","run_started_at":"2026-09-23T15:04:05Z"},
            {"updated_at":"2026-09-23T15:04:35Z","run_started_at":"2026-09-23T15:04:05Z"},
            {"updated_at":"2026-09-23T15:04:05Z","run_started_at":null}
        ]}"#;
        let usage = parse_usage_json(json).unwrap();
        assert_eq!(usage, UsageMinutes { runs: 2, minutes: 3.0, capped: false });
        assert!(parse_usage_json("не json").is_err());
        let mut many = String::from(r#"{"workflow_runs":["#);
        for _ in 0..100 {
            many.push_str(r#"{"updated_at":"2026-09-23T15:04:35Z","run_started_at":"2026-09-23T15:04:05Z"},"#);
        }
        many.push_str(r#"{"updated_at":"2026-09-23T15:04:35Z","run_started_at":"2026-09-23T15:04:05Z"}]}"#);
        assert!(parse_usage_json(&many).unwrap().capped, "100 прогонов на странице — потолок");
        // Запросы строятся только к api.github.com и только в /repos/…
        assert!(runs_path("Owner/Repo", "2026-09-01").starts_with("/repos/Owner/Repo/actions/runs?"));
        assert!(runs_path("Owner/Repo", "2026-09-01").contains("%3E%3D2026-09-01"), ">= закодирован");
    }

    #[test]
    fn demo_snapshot_is_fictional_and_sorted() {
        let snapshot = demo_resources_snapshot();
        assert!(!snapshot.disks.is_empty());
        assert!(snapshot.builds.len() >= 2);
        assert!(snapshot.builds.windows(2).all(|w| w[0].bytes >= w[1].bytes), "сборки по убыванию");
        assert!(snapshot.builds.iter().all(|b| b.bytes > 0), "размеры демо выдуманы, не из папок");
        assert!(snapshot.smart.is_ok());
    }
}
