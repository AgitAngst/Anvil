//! Специализированные карточки Кузницы GPUI (задача 7.1 OpenSpec
//! `migrate-anvil-desktop`): строка серверов Amber в карточке проекта, где есть
//! amber-admin, — та же, что `ui/amber.rs` в egui: одна строка по сводке
//! amber-admin, подробности — в самом amber-admin.
//!
//! Данные настоящие: общее ядро `anvil_core::amber` следит за файлом сводки
//! amber-admin на диске. Ветка недоступности честная, как в egui: нет сводки,
//! сводка не читается, серверов нет. В демо файл не трогается вовсе: там
//! вымышленная сводка (`demo_summary`), честно подписанная на карточке.
//! Открытие amber-admin — рабочая операция: только при `can_edit()`, в демо и
//! чтении кнопка отключена и ничего не запускается и не собирается.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Instant;

use anvil_core::amber::{self, Health, Server, Summary};
use anvil_core::config::Output;
use anvil_core::deck::{Kind, ProjectInput};
use anvil_core::installs;
use anvil_core::runs;
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Button, Card, CardTitle, Dot, Mono, Note, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, FocusHandle, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние кнопки и фокуса карточки Amber в Кузнице: наблюдение за файлом
/// сводки (общее ядро, чтение не чаще раза в 3 с) и одна ручка Tab кнопки
/// «Открыть amber-admin» (создаётся один раз при первом показе, как ручки
/// страницы программы: новая ручка каждый кадр теряла бы место в Tab).
#[derive(Default)]
pub(super) struct State {
    watch: amber::Watch,
    open_focus: Option<FocusHandle>,
}

impl State {
    /// Сводка для карточки: настоящая — из файла amber-admin (рабочий и
    /// read-only режимы), в демо — вымышленная, файл на диске не трогается.
    fn summary(&mut self, real: bool) -> Option<Result<Summary, String>> {
        if real {
            self.watch.get().cloned()
        } else {
            Some(Ok(demo_summary(anvil_core::i18n::now())))
        }
    }

    /// Ручка фокуса кнопки открытия: одна на всё время жизни карточки.
    fn focus(&mut self, cx: &mut Context<ShellView>) -> FocusHandle {
        self.open_focus.get_or_insert_with(|| tab_stop_handle(cx)).clone()
    }
}

/// Вымышленная сводка демо: два сервера с заведомо учебными именами, один
/// работает, второй недоступен — обе ветки чипа видны без настоящих машин.
fn demo_summary(now: i64) -> Summary {
    Summary {
        checked_at: now - 300,
        servers: vec![
            Server {
                name: "demo-home".to_owned(),
                health: "up".to_owned(),
                version: Some("0.3.0".to_owned()),
                members: Some(5),
                online: Some(2),
            },
            Server {
                name: "demo-spare".to_owned(),
                health: "unreachable".to_owned(),
                version: None,
                members: None,
                online: None,
            },
        ],
    }
}

/// Подходит ли вход проекта карточке: Rust-проект, у которого cargo видит
/// бинарник amber-admin (как `has_admin` в egui по `meta().bins`).
fn project_has_admin(input: &ProjectInput) -> bool {
    input.kind == Kind::Rust
        && input
            .bins
            .as_ref()
            .is_some_and(|bins| bins.iter().any(|bin| bin.name == amber::ADMIN))
}

/// Вход выбранного проекта, если карточка ему подходит; иначе `None` —
/// вызывающий показывает пустой кадр, как egui на проектах без amber-admin.
fn suitable<'a>(inputs: &'a [ProjectInput], project: &Path) -> Option<&'a ProjectInput> {
    inputs
        .iter()
        .find(|input| anvil_core::source::same_dir(&input.path, project) && project_has_admin(input))
}

/// Тон точки и слова состояния сервера — как `health` в egui, но поверх общей
/// классификации ядра; слово рядом с точкой всегда (цвет — не единственный
/// носитель смысла, `docs/STYLE.md`).
fn health(code: &str) -> (Tone, &'static str) {
    match Health::classify(code) {
        Health::Up => (Tone::Success, t("работает")),
        Health::Down => (Tone::Danger, t("служба остановлена")),
        Health::Unreachable => (Tone::Danger, t("недоступен")),
        Health::Bare => (Tone::Neutral, t("Amber не стоит")),
        Health::Unknown => (Tone::Neutral, t("не проверен")),
    }
}

/// «2/5» под чипом: только когда обе цифры известны, как в egui.
fn members_text(server: &Server) -> Option<String> {
    match (server.online, server.members) {
        (Some(online), Some(members)) => Some(format!("{online}/{members}")),
        _ => None,
    }
}

/// Что карточка покажет по результату чтения сводки: четыре ветки egui
/// (`line`) одним типом — их и проверяют тесты внизу.
#[derive(Debug, PartialEq)]
enum CardData {
    /// Сводки нет: amber-admin на этой машине ещё не проверял серверы.
    Missing,
    /// Сводка не читается: текст ошибки — из чтения файла, как есть.
    Unreadable(String),
    /// Сводка прочитана, серверов в ней нет.
    Empty,
    /// Сводка прочитана: чипы серверов и «проверено … назад».
    Ready(Summary),
}

fn card_data(summary: Option<Result<Summary, String>>) -> CardData {
    match summary {
        None => CardData::Missing,
        Some(Err(error)) => CardData::Unreadable(error),
        Some(Ok(summary)) if summary.servers.is_empty() => CardData::Empty,
        Some(Ok(summary)) => CardData::Ready(summary),
    }
}

/// Чип сервера: точка, имя для людей (адрес не виден — только метка), версия,
/// «в сети» и слово состояния — как `server_chip` в egui, со словом состояния
/// текстом (подсказки при наведении у точки в наборе нет).
fn server_row(palette: Palette, server: &Server) -> Div {
    let (tone, state) = health(&server.health);
    let body = anvil_gpui::typography::BODY;
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(Dot::decorative(palette, tone))
        .child(
            div()
                .font(body.font())
                .text_size(body.size_px())
                .text_color(col(palette.text))
                .child(amber::label(&server.name).to_owned()),
        );
    if let Some(version) = &server.version {
        row = row.child(Mono::decorative(palette, version.clone()));
    }
    if let Some(text) = members_text(server) {
        row = row.child(Note::decorative(palette, text));
    }
    row.child(Note::decorative(palette, state.to_owned()))
}

impl ShellView {
    /// Карточка «Серверы Amber» в сводку проекта Кузницы: пустой кадр, если
    /// проекта не выбрано или у него нет amber-admin; иначе сводка
    /// amber-admin (настоящая или демо — см. `State::summary`) и кнопка
    /// открытия. Вставка — после сводки проекта; в демо и read-only кнопка
    /// отключена (`can_edit()` ложен), карточка только показывает данные.
    pub(super) fn forge_special(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(project) = self.forge_project_path() else { return div() };
        if suitable(&self.inputs, &project).is_none() {
            return div();
        }
        let editable = self.can_edit();
        // Настоящий файл читаем только вне демо: демо живёт в памяти и не
        // должно видеть настоящие серверы машины (как снимок Пульта).
        let real = self.working.is_some() || self.config_path.is_some();
        let data = card_data(self.forge_special.summary(real));
        let checked = match &data {
            CardData::Ready(summary) => {
                Some(format!("{} {}", t("проверено"), anvil_core::i18n::ago(summary.checked_at)))
            }
            _ => None,
        };
        // Подсказка кнопки — её доступное имя (у `Button` набора нет tooltip):
        // та же фраза, что всплывает у кнопки в egui при наведении.
        let installed = self.snapshot.installed.get(amber::ADMIN).is_some_and(|found| found.current.is_some());
        let hint = if installed {
            t("Запустить установленный amber-admin")
        } else {
            t("Собрать и запустить amber-admin из проекта")
        };
        let task_key = format!("build:{}", anvil_core::deck::key(&project, amber::ADMIN));
        let building = self.runtime_tasks.contains_key(&task_key);
        let focus = self.forge_special.focus(cx);

        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        match data {
            CardData::Missing => {
                body = body.child(Note::decorative(palette, t("сводки нет — проверьте серверы в amber-admin")));
            }
            CardData::Unreadable(error) => {
                body = body.child(Note::decorative(palette, format!("{}: {error}", t("сводка не читается"))));
            }
            CardData::Empty => {
                body = body.child(Note::decorative(palette, t("серверов в amber-admin нет")));
            }
            CardData::Ready(summary) => {
                for server in &summary.servers {
                    body = body.child(server_row(palette, server));
                }
            }
        }
        if !real {
            body = body.child(Note::decorative(palette, t("Демо: сводка вымышлена, серверы не проверяются")));
        }
        if !editable {
            body = body.child(Note::decorative(
                palette,
                t("данные только для чтения: запуск и сохранение отключены"),
            ));
        }

        let mut actions = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        if let Some(checked) = checked {
            actions = actions.child(Note::decorative(palette, checked));
        }
        actions = actions.child(div().flex_1().min_w(px(0.0)));
        let label = if building { t("Сборка amber-admin…") } else { t("Открыть amber-admin") };
        actions = actions.child(
            Button::secondary(palette, "shell-forge-amber-open", hint)
                .label(label)
                .disabled(!editable || building)
                .focus(focus)
                .on_click(cx, |this, _window, cx| this.open_amber_admin(cx)),
        );

        let card = Card::new(palette, "shell-forge-amber", t("Серверы Amber"))
            .child(CardTitle::decorative(palette, Icon::Server, t("Серверы Amber")))
            .child(div().h(px(sizes::GAP_Y)))
            .child(body)
            .child(div().h(px(sizes::GAP_Y)))
            .child(actions);
        div().w_full().child(card)
    }

    /// Открыть amber-admin выбранного проекта: установленная копия — сразу,
    /// иначе сборка из кода и запуск (как `open_amber_admin` в egui). Только
    /// в рабочем режиме: демо и read-only сюда не попадают (кнопка отключена,
    /// а метод повторно проверяет). Предмет Пульта для amber-admin, если он
    /// есть, запускается общим путём Пульта (`run_item`); скрытый из Пульта
    /// бинарник запускается здесь напрямую — установленной копией либо
    /// фоновой сборкой, без обращения к серверам.
    fn open_amber_admin(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(project) = self.forge_project_path() else { return };
        if suitable(&self.inputs, &project).is_none() {
            return;
        }
        if let Some(index) = self.items.iter().position(|item| {
            item.bin.as_deref() == Some(amber::ADMIN) && anvil_core::source::same_dir(&item.project, &project)
        }) {
            self.run_item(index, false, false, cx);
            return;
        }

        let key = anvil_core::deck::key(&project, amber::ADMIN);
        if self.launch_guard.launching(&key, Instant::now()) {
            return;
        }
        // Установленная копия: свежее чтение диска один раз на нажатие
        // (в рендере диск не трогаем — там снимок Пульта).
        if let Some(installed) = installs::inspect(amber::ADMIN) {
            let current = installs::root(amber::ADMIN).join("current");
            let exe = current.join(format!("{}{}", amber::ADMIN, std::env::consts::EXE_SUFFIX));
            if !exe.is_file() {
                self.push_toast(format!("{}: {}", amber::ADMIN, t("не установлен")), Tone::Danger, cx);
                return;
            }
            let version = installed.current.unwrap_or_default();
            let source = if version.is_empty() {
                "установлена".to_owned()
            } else {
                format!("установлена {version}")
            };
            let tag = runs::Tag {
                key: key.clone(),
                name: amber::ADMIN.to_owned(),
                profile: String::new(),
                source,
                log: matches!(self.config.runs.output, Output::All),
                service: false,
                from_code: false,
            };
            let spec = runs::Launch { exe, args: Vec::new(), dir: current, env: Vec::new(), tag: Some(tag) };
            match runs::start(&spec) {
                Ok(_) => {
                    self.launch_guard.begin(&key, Instant::now());
                    self.config.deck.launched.insert(key, anvil_core::i18n::now());
                    self.save_settings(cx);
                    self.refresh_live(cx);
                }
                Err(error) => {
                    self.push_toast(format!("{}: {error}", amber::ADMIN), Tone::Danger, cx);
                }
            }
            return;
        }

        // Сборка из кода в фоне и запуск после неё — как у предметов Пульта,
        // только без отдельной папки и занятого exe (здесь предмета нет).
        let task_key = format!("build:{key}");
        if self.runtime_tasks.contains_key(&task_key) {
            self.push_toast(t("Сборка этого предмета уже идёт").to_owned(), Tone::Neutral, cx);
            return;
        }
        let settings = self.config.project(&project);
        let tag = runs::Tag {
            key: key.clone(),
            name: amber::ADMIN.to_owned(),
            profile: String::new(),
            source: "сборка".to_owned(),
            log: !matches!(self.config.runs.output, Output::Nothing),
            service: false,
            from_code: true,
        };
        let job = AmberBuild { project, release: settings.release, jobs: self.config.build_jobs, tag };
        let bg = cx.background_executor().spawn(async move { amber_build_and_start(job) });
        let done_key = task_key.clone();
        let launch_key = key.clone();
        self.runtime_tasks.insert(
            task_key,
            cx.spawn(async move |this, cx| {
                let result = bg.await;
                let _ = this.update(cx, |this, cx| {
                    this.runtime_tasks.remove(&done_key);
                    match result {
                        Ok(_) => {
                            this.launch_guard.begin(&launch_key, Instant::now());
                            this.config.deck.launched.insert(launch_key, anvil_core::i18n::now());
                            this.save_settings(cx);
                            this.refresh_live(cx);
                        }
                        Err(error) => {
                            this.push_toast(error, Tone::Danger, cx);
                        }
                    }
                });
            }),
        );
    }
}

/// Всё для фоновой сборки amber-admin из кода и запуска после неё одним куском.
struct AmberBuild {
    project: PathBuf,
    release: bool,
    jobs: u32,
    tag: runs::Tag,
}

/// Фоновая сборка cargo и запуск после неё. Блокирующая работа — только здесь,
/// на фоновом исполнителе; в ошибку уходит строка для тоста как есть (как
/// `runtime_build_and_start` у предметов Пульта, но без отдельной папки).
fn amber_build_and_start(mut job: AmberBuild) -> Result<u32, String> {
    let name = job.tag.name.clone();
    let failed = |detail: String| format!("{}: {name}: {detail}", t("Сборка не удалась"));

    let meta = anvil_core::meta::meta_locked(&job.project).ok();
    let package =
        meta.as_ref().and_then(|meta| meta.bins.iter().find(|bin| bin.name == amber::ADMIN).map(|bin| bin.package.clone()));
    let workspace = meta.as_ref().is_some_and(|meta| meta.packages > 1);
    let target = match meta.as_ref().filter(|meta| !meta.target_dir.as_os_str().is_empty()) {
        Some(meta) => meta.target_dir.clone(),
        None => job.project.join("target"),
    };
    let mut exe_name = amber::ADMIN.to_owned();
    exe_name.push_str(std::env::consts::EXE_SUFFIX);
    let exe = target.join(if job.release { "release" } else { "debug" }).join(exe_name);

    let mut cargo_args: Vec<String> = vec!["build".to_owned()];
    if workspace && let Some(package) = &package {
        cargo_args.push("-p".to_owned());
        cargo_args.push(package.clone());
    }
    cargo_args.push("--bin".to_owned());
    cargo_args.push(amber::ADMIN.to_owned());
    if job.release {
        cargo_args.push("--release".to_owned());
    }
    if job.jobs > 0 {
        cargo_args.push("-j".to_owned());
        cargo_args.push(job.jobs.to_string());
    }

    let mut cmd = Command::new("cargo");
    cmd.args(&cargo_args).current_dir(&job.project).stdin(Stdio::null()).env("GIT_TERMINAL_PROMPT", "0");
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().map_err(|error| failed(error.to_string()))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let line = stderr.lines().rev().find(|line| !line.trim().is_empty()).map(str::trim).unwrap_or_default();
        let line = if line.chars().count() > 200 { line.chars().take(200).collect::<String>() } else { line.to_owned() };
        return Err(failed(line));
    }
    if !exe.is_file() {
        return Err(failed(exe.display().to_string()));
    }

    // Метка сборки — свежий коммит, а не снимок на момент постановки задачи.
    if let Some(head) = amber_git_short(&job.project) {
        job.tag.source = format!("сборка {head}");
    }
    let spec = runs::Launch {
        exe,
        args: Vec::new(),
        dir: job.project.clone(),
        env: Vec::new(),
        tag: Some(job.tag.clone()),
    };
    runs::start(&spec).map_err(|error| format!("{name}: {error}"))
}

/// Короткий хеш `HEAD` проекта для метки сборки; нет git — `None`.
fn amber_git_short(project: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(["rev-parse", "--short", "HEAD"]).current_dir(project).stdin(Stdio::null());
    anvil_platform::apply_child_options(&mut cmd, anvil_platform::ChildOptions::hidden());
    let output = cmd.output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::deck::BinInput;

    fn input(path: &str, kind: Kind, bins: Option<Vec<BinInput>>) -> ProjectInput {
        ProjectInput { path: PathBuf::from(path), kind, bins, engine_version: None, no_git: false, icon_name: None }
    }

    fn bin(name: &str) -> BinInput {
        BinInput { name: name.to_owned(), gui: true, role_hint: None, name_hint: None, hidden: false }
    }

    fn server(name: &str, health: &str) -> Server {
        Server { name: name.to_owned(), health: health.to_owned(), version: None, members: None, online: None }
    }

    #[test]
    fn suitable_only_rust_project_with_amber_admin() {
        let amber = input(r"E:\demo\amber", Kind::Rust, Some(vec![bin("amber-admin"), bin("amber-desktop")]));
        let plain = input(r"E:\demo\plain", Kind::Rust, Some(vec![bin("plain-desktop")]));
        let unread = input(r"E:\demo\unread", Kind::Rust, None);
        let godot = input(r"E:\demo\game", Kind::Godot, Some(vec![bin("amber-admin")]));
        let inputs = vec![amber, plain, unread, godot];

        assert!(suitable(&inputs, Path::new(r"E:\demo\amber")).is_some());
        // Тот же каталог другим регистром и разделителями — тот же проект.
        assert!(suitable(&inputs, Path::new("e:/DEMO/Amber/")).is_some());
        assert!(suitable(&inputs, Path::new(r"E:\demo\plain")).is_none(), "без amber-admin карточки нет");
        assert!(suitable(&inputs, Path::new(r"E:\demo\unread")).is_none(), "cargo ещё не читали — карточки нет");
        assert!(suitable(&inputs, Path::new(r"E:\demo\game")).is_none(), "не Rust-проект — карточки нет");
        assert!(suitable(&inputs, Path::new(r"E:\demo\missing")).is_none(), "нет такого проекта — пусто");
        assert!(suitable(&[], Path::new(r"E:\demo\amber")).is_none(), "пустой список — пусто");
    }

    #[test]
    fn health_words_match_egui() {
        assert_eq!(health("up"), (Tone::Success, t("работает")));
        assert_eq!(health("down"), (Tone::Danger, t("служба остановлена")));
        assert_eq!(health("unreachable"), (Tone::Danger, t("недоступен")));
        assert_eq!(health("bare"), (Tone::Neutral, t("Amber не стоит")));
        assert_eq!(health("unknown"), (Tone::Neutral, t("не проверен")));
        assert_eq!(health(""), (Tone::Neutral, t("не проверен")));
    }

    #[test]
    fn card_data_covers_unavailable_branches() {
        assert_eq!(card_data(None), CardData::Missing);
        assert_eq!(card_data(Some(Err("бито".to_owned()))), CardData::Unreadable("бито".to_owned()));
        assert_eq!(card_data(Some(Ok(Summary { checked_at: 7, servers: Vec::new() }))), CardData::Empty);
        let ready = Summary { checked_at: 7, servers: vec![server("home", "up")] };
        assert_eq!(card_data(Some(Ok(ready.clone()))), CardData::Ready(ready));
    }

    #[test]
    fn members_text_needs_both_counts() {
        let mut both = server("home", "up");
        both.online = Some(2);
        both.members = Some(5);
        assert_eq!(members_text(&both).as_deref(), Some("2/5"));
        let mut only_online = server("home", "up");
        only_online.online = Some(2);
        assert_eq!(members_text(&only_online), None);
        assert_eq!(members_text(&server("home", "up")), None);
    }

    #[test]
    fn demo_summary_is_fictional() {
        let summary = demo_summary(10_000);
        assert_eq!(summary.checked_at, 9_700);
        assert_eq!(summary.servers.len(), 2);
        assert!(summary.servers.iter().all(|s| s.name.starts_with("demo-")), "имена серверов демо вымышлены");
        assert_eq!(Health::classify(&summary.servers[0].health), Health::Up);
        assert_eq!(Health::classify(&summary.servers[1].health), Health::Unreachable);
        assert_eq!(members_text(&summary.servers[0]).as_deref(), Some("2/5"));
    }

    #[test]
    fn demo_state_never_reads_real_file() {
        // Не настоящий режим: сводка всегда вымышленная, `Watch` не зовётся —
        // на машине разработчика файл amber-admin может быть настоящим.
        let mut state = State::default();
        let summary = state.summary(false).expect("демо-сводка есть всегда");
        let summary = summary.expect("демо-сводка читается из памяти, а не с диска");
        assert_eq!(summary.servers, demo_summary(0).servers, "серверы — вымышленные демо");
        assert!(state.watch.summary.is_none(), "настоящий файл в демо не читался");
    }
}
