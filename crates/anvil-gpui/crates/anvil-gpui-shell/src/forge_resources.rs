//! Экран «Ресурсы и бюджет» Кузницы (задача 7.1 OpenSpec
//! `migrate-anvil-desktop`): диски и SMART, размеры сборок и бюджет минут
//! GitHub Actions — тот же состав, что egui (`crates/anvil/src/ui/resources.rs`).
//! Снимок читается в фоне (`anvil_core::resources::read` поверх платформы),
//! экран показывает прежний снимок, пока читается новый; в демо снимок
//! вымышленный и платформа не трогается.
//!
//! Честные отличия среза:
//! - минуты Actions GPUI-оболочка пока не читает (чтения GitHub нет, как и
//!   хранилища токена в настройках): виден и правится только бюджет
//!   `actions_quota`, трата честно подписана недоступной, а не выдумана;
//! - очистка сборки — `cargo clean` в фоне после того же подтверждения,
//!   что в egui; работает только при `can_edit()`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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
        let input = resources_input_of(&self.resources_pairs());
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

    /// Очистить сборку проекта в фоне; только в рабочем режиме.
    fn resources_clean_start(&mut self, project: PathBuf, cx: &mut Context<Self>) {
        if !self.can_edit() {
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
                t("Очистка сборок и бюджет сейчас недоступны: оболочка работает без сохранения (демо или файл настроек недоступен для записи)."),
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

        // Бюджет минут Actions: лимит правится ползунком и сохраняется,
        // сами минуты оболочка GPUI пока не читает — честно подписано.
        page = page.child(SectionLabel::new(
            palette,
            "shell-resources-minutes",
            t("Минуты GitHub Actions в этом месяце"),
        ));
        let quota = self.config.actions_quota;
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
        page = page.child(Note::decorative(
            palette,
            t("Трату минут оболочка GPUI пока не читает: чтение GitHub не подключено, как и токен в настройках. Лимит выше сохраняется и сработает, когда чтение появится; оценка в egui-версии считается по длительности прогонов."),
        ));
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
                        this.resources_clean_start(confirm_project.clone(), cx);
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
    fn demo_snapshot_is_fictional_and_sorted() {
        let snapshot = demo_resources_snapshot();
        assert!(!snapshot.disks.is_empty());
        assert!(snapshot.builds.len() >= 2);
        assert!(snapshot.builds.windows(2).all(|w| w[0].bytes >= w[1].bytes), "сборки по убыванию");
        assert!(snapshot.builds.iter().all(|b| b.bytes > 0), "размеры демо выдуманы, не из папок");
        assert!(snapshot.smart.is_ok());
    }
}
