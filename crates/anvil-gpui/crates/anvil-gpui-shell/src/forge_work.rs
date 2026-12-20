//! Экран «Ход работы» Кузницы GPUI (задача 7.1 OpenSpec `migrate-anvil-desktop`):
//! перенос egui-экрана (`crates/anvil/src/ui/work.rs`) на общую логику ядра
//! (`anvil_core::work`: планы `.claude/progress`, сессии `.claude/projects`).
//!
//! Источник данных один на экран, но режим задаёт оболочка:
//! - демо (`ShellView::live`) — вымышленный снимок `demo_snapshot`, диск не читается;
//! - рабочий профиль (`can_edit()`) — настоящее чтение `~/.claude` в фоновой
//!   задаче GPUI, пока лёжащее на экране — прежний снимок, без снимка — «Читаю…»;
//! - всё остальное (чтение явного `--config`) — недоступно: операции экрана
//!   (перечитать) по общему правилу оболочки делает только `can_edit()`.
//!
//! Ожидается, что `ShellView` держит поле `forge_work: forge_work::State` и
//! маршрут `ForgeWork` зовёт `forge_work(...)`; здесь только экран и его состояние.

use anvil_core::work::{Plan, Session, Snapshot, Stage, StageState};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Card, Dot, EmptyState, IconButton, Mono, Note, Progress, SectionLabel, Spinner, Title, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Task, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Откуда экран берёт снимок в этом запуске (чистая функция — для тестов).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Source {
    /// Заполненное демо: вымышленные планы и сессии.
    Demo,
    /// Пустое демо: вымышленный пустой снимок.
    DemoEmpty,
    /// Рабочий профиль: настоящее чтение в фоне.
    Real,
    /// Источник недостижим в текущем режиме (чтение только для чтения).
    Unavailable,
}

fn source_for(demo: bool, empty: bool, can_edit: bool) -> Source {
    if demo {
        if empty { Source::DemoEmpty } else { Source::Demo }
    } else if can_edit {
        Source::Real
    } else {
        Source::Unavailable
    }
}

/// Состояние экрана: снимок, занятость чтения и его живучесть. `Task` держит
/// фоновую доставку: замена ручки отменяет прежнюю, а `generation` отсекает
/// поздний ответ того же чтения, если ручку успели заменить.
#[derive(Default)]
pub(super) struct State {
    snapshot: Option<Snapshot>,
    busy: bool,
    started: bool,
    unavailable: bool,
    generation: u64,
    task: Option<Task<()>>,
    focus_refresh: Option<FocusHandle>,
}

impl State {
    /// Начать чтение: занятый экран второго не запускает.
    fn begin(&mut self) -> Option<u64> {
        if self.busy {
            return None;
        }
        self.busy = true;
        self.generation += 1;
        Some(self.generation)
    }

    /// Применить снимок чтения `generation`; протухший ответ не трогает экран.
    fn apply_ok(&mut self, generation: u64, snapshot: Snapshot) -> bool {
        if generation != self.generation {
            return false;
        }
        self.snapshot = Some(snapshot);
        self.busy = false;
        self.started = true;
        self.unavailable = false;
        true
    }

    /// Источник недоступен (нет папки `.claude`): прежний снимок не выбрасываем.
    fn apply_unavailable(&mut self, generation: u64) -> bool {
        if generation != self.generation {
            return false;
        }
        self.busy = false;
        self.started = true;
        self.unavailable = true;
        true
    }
}

/// Вымышленный снимок демо на момент `now`; пустой вариант — как `--demo-empty`.
fn demo_snapshot(now: i64, empty: bool) -> Snapshot {
    if empty {
        return Snapshot { read: now, ..Snapshot::default() };
    }
    let stage = |ru: &str, en: &str, est: f64, state: StageState, start: Option<f64>, note: Option<&str>| Stage {
        ru: ru.to_owned(),
        en: en.to_owned(),
        est,
        state,
        start,
        note: note.map(str::to_owned),
    };
    Snapshot {
        read: now,
        plans: vec![
            Plan {
                project: "demo".to_owned(),
                ru: "Сборка демо".to_owned(),
                en: "Demo build".to_owned(),
                finished: false,
                created: (now - 3600) as f64,
                updated: (now - 60) as f64,
                stages: vec![
                    stage("Подготовка", "Preparation", 10.0, StageState::Done, Some((now - 3600) as f64), None),
                    stage(
                        "Сборка",
                        "Build",
                        30.0,
                        StageState::Running,
                        Some((now - 900) as f64),
                        Some("в работе"),
                    ),
                    stage("Проверка", "Check", 20.0, StageState::Pending, None, None),
                    stage("Публикация", "Publish", 50.0, StageState::Skipped, None, None),
                ],
            },
            Plan {
                project: "demo".to_owned(),
                ru: "Проверка демо".to_owned(),
                en: "Demo check".to_owned(),
                finished: true,
                created: (now - 90_000) as f64,
                updated: (now - 80_000) as f64,
                stages: vec![stage("Прогон", "Run", 15.0, StageState::Failed, Some((now - 81_000) as f64), None)],
            },
        ],
        sessions: vec![
            Session {
                project: "Demo".to_owned(),
                title: "Сделай этап восстановления".to_owned(),
                modified: now - 30,
                active: true,
            },
            Session { project: "Demo".to_owned(), title: String::new(), modified: now - 7200, active: false },
        ],
    }
}

fn stage_tone(state: StageState) -> Tone {
    match state {
        StageState::Done => Tone::Success,
        StageState::Running => Tone::Accent,
        StageState::Failed => Tone::Danger,
        StageState::Pending | StageState::Skipped => Tone::Neutral,
    }
}

fn minutes(value: f64) -> String {
    anvil_core::work::minutes_label(value, t("ч"), t("мин"))
}

impl ShellView {
    /// Источник экрана по факту запуска: демо живёт в памяти, настоящее
    /// чтение — только рабочий профиль; чтение явного конфига не трогаем.
    fn forge_work_source(&self) -> Source {
        source_for(self.demo_mode(), self.inputs.is_empty(), self.can_edit())
    }

    /// Перечитать `~/.claude` в фоне (рабочая операция — только `can_edit()`):
    /// есть снимок — он остаётся на экране до ответа; второй запуск при
    /// занятом чтении не стартует.
    fn forge_work_refresh(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.can_edit() {
            return false;
        }
        let Some(generation) = self.forge_work.begin() else { return false };
        let Some(claude) = anvil_core::work::claude_dir() else {
            self.forge_work.apply_unavailable(generation);
            cx.notify();
            return false;
        };
        let read = cx.background_executor().spawn(async move { anvil_core::work::read(&claude) });
        self.forge_work.task = Some(cx.spawn(async move |this, cx| {
            let snapshot = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.forge_work.apply_ok(generation, snapshot) {
                    this.forge_work.task = None;
                    if this.route == super::Route::ForgeWork && this.can_edit() {
                        this.forge_work.task = Some(cx.spawn(async move |view, cx| {
                            cx.background_executor().timer(std::time::Duration::from_secs(5)).await;
                            let _ = view.update(cx, |view,cx| {
                                if view.route == super::Route::ForgeWork {
                                    view.forge_work_refresh(cx);
                                } else {
                                    view.forge_work.started = false;
                                }
                            });
                        }));
                    }
                    cx.notify();
                }
            });
        }));
        true
    }

    /// Экран «Ход работы»: заголовок с перечитыванием, планы карточками и
    /// сессии Claude за сутки — как egui (`ui/work.rs`).
    pub(super) fn forge_work(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let _ = window;
        let source = self.forge_work_source();
        let now_i = anvil_core::i18n::now();
        let now = now_i as f64;
        let english = anvil_core::i18n::is_english();
        // Стартовое состояние без фоновой работы там, где чтения нет.
        match source {
            Source::Demo | Source::DemoEmpty => {
                if self.forge_work.snapshot.is_none() {
                    self.forge_work.snapshot = Some(demo_snapshot(now_i, source == Source::DemoEmpty));
                    self.forge_work.started = true;
                }
            }
            Source::Real => {
                if !self.forge_work.busy && !self.forge_work.started {
                    // Фоновая задача ставится здесь же, при первом показе.
                    self.forge_work_refresh(cx);
                }
            }
            Source::Unavailable => {}
        }
        let editable = self.can_edit() && source == Source::Real;
        let busy = self.forge_work.busy;
        let unavailable = self.forge_work.unavailable;
        let read_at = self.forge_work.snapshot.as_ref().map(|snapshot| snapshot.read);
        let focus_refresh = {
            let state = &mut self.forge_work;
            state.focus_refresh.get_or_insert_with(|| tab_stop_handle(cx)).clone()
        };

        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(div().flex_1().min_w(px(0.0)).child(Title::decorative(palette, t("Ход работы"))));
        if busy {
            header = header.child(Spinner::at(palette, ElementId::from("shell-forge-work-spinner"), t("Читаю…")));
        }
        if let Some(read) = read_at {
            header = header.child(Note::decorative(
                palette,
                format!("{} {}", t("Прочитано"), anvil_core::i18n::ago(read)),
            ));
        }
        header = header.child(
            IconButton::at(palette, ElementId::from("shell-forge-work-refresh"), Icon::Refresh, t("Перечитать"))
                .tooltip(t("Перечитать"))
                .disabled(!editable || busy)
                .focus(focus_refresh)
                .on_click(cx, |this, _window, cx| {
                    this.forge_work_refresh(cx);
                }),
        );

        let mut page = Self::page_base(palette).text_color(col(palette.text));
        page = page.child(header);
        page = page.child(Note::decorative(
            palette,
            t("Планы пишет скилл progress в папку .claude/progress, сессии берутся из .claude/projects."),
        ));
        if source == Source::Demo || source == Source::DemoEmpty {
            page = page.child(Note::decorative(palette, t("Демо-данные: планы и сессии выдуманы, диск не читается.")));
        }

        let mut body = div()
            .id(ElementId::from("shell-forge-work-body"))
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y));
        let snapshot = self.forge_work.snapshot.clone();
        match (source, snapshot) {
            (Source::Unavailable, _) => {
                body = body.child(
                    EmptyState::new(
                        palette,
                        "shell-forge-work-unavailable",
                        t("Источник недоступен"),
                        Icon::Warning,
                        t("Источник недоступен"),
                    )
                    .text(t("Чтение ~/.claude доступно только в рабочем профиле.")),
                );
            }
            (_, None) if unavailable => {
                body = body.child(
                    EmptyState::new(
                        palette,
                        "shell-forge-work-missing",
                        t("Источник недоступен"),
                        Icon::Warning,
                        t("Источник недоступен"),
                    )
                    .text(t("Папка .claude не найдена: нет USERPROFILE/HOME.")),
                );
            }
            (_, None) => {
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Spinner::at(palette, ElementId::from("shell-forge-work-loading"), t("Читаю…")))
                        .child(Note::decorative(palette, t("Читаю…"))),
                );
            }
            (_, Some(snapshot)) => {
                if unavailable {
                    body = body.child(Note::decorative(
                        palette,
                        t("Папка .claude не найдена: нет USERPROFILE/HOME."),
                    ));
                }
                let plans = anvil_core::work::visible_plans(&snapshot, now);
                body = body.child(SectionLabel::decorative(palette, t("Задачи")));
                if plans.is_empty() {
                    body = body.child(
                        EmptyState::new(palette, "shell-forge-work-empty", t("Планов нет"), Icon::Clock, t("Планов нет"))
                            .text(t("Долгая задача с планом появится здесь, пока идёт, и ещё сутки после конца.")),
                    );
                }
                for (index, plan) in plans.iter().enumerate() {
                    body = body.child(plan_card(palette, index, plan, now, english));
                }
                body = body.child(SectionLabel::decorative(palette, t("Сессии Claude за сутки")));
                if snapshot.sessions.is_empty() {
                    body = body.child(Note::decorative(palette, t("Сессий за последние сутки нет.")));
                }
                for session in &snapshot.sessions {
                    body = body.child(session_row(palette, session, english));
                }
            }
        }
        page.child(body)
    }
}

fn plan_card(palette: Palette, index: usize, plan: &Plan, now: f64, english: bool) -> Card {
    let title = plan.title(english).to_owned();
    let (label, tone) = if plan.failed() {
        (t("упала"), Tone::Danger)
    } else if plan.finished {
        (t("готово"), Tone::Success)
    } else {
        (t("идёт"), Tone::Accent)
    };
    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(div().child(title.clone()))
        .child(Badge::decorative(palette, tone, label))
        .child(Note::decorative(palette, plan.project.clone()));

    let fraction = if plan.finished { 1.0 } else { plan.fraction(now) };
    let mut progress_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(Progress::at(
                    palette,
                    ElementId::named_usize("shell-forge-work-progress", index),
                    title.clone(),
                    Some(fraction),
                )),
        )
        .child(Note::decorative(palette, format!("{:.0} %", fraction * 100.0)));
    if !plan.finished {
        let left = plan.remaining_minutes(now);
        if left > 0.0 {
            progress_row =
                progress_row.child(Note::decorative(palette, format!("· {} {}", t("осталось ≈"), minutes(left))));
        }
    }

    let mut card = Card::at(palette, ElementId::named_usize("shell-forge-work-plan", index), title)
        .child(head)
        .child(div().h(px(sizes::GAP_Y)))
        .child(progress_row);
    for stage in &plan.stages {
        let name = if english && !stage.en.is_empty() { &stage.en } else { &stage.ru };
        let color = if stage.state == StageState::Skipped { palette.faint } else { palette.text };
        let mut row = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Dot::decorative(palette, stage_tone(stage.state)))
            .child(div().text_color(col(color)).child(name.clone()));
        if stage.est > 0.0 {
            row = row.child(Note::decorative(palette, format!("≈ {}", minutes(stage.est))));
        }
        card = card.child(row);
        if let Some(note) = &stage.note {
            card = card.child(
                div()
                    .pl(px(18.0))
                    .child(Mono::decorative(palette, note.clone()).color(palette.weak).truncate(true)),
            );
        }
    }
    card
}

fn session_row(palette: Palette, session: &Session, _english: bool) -> Div {
    let title = if session.title.is_empty() { t("без названия").to_owned() } else { session.title.clone() };
    let mut row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .child(Dot::decorative(palette, if session.active { Tone::Accent } else { Tone::Neutral }))
        .child(div().text_color(col(palette.text)).child(session.project.clone()))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .justify_end()
                .child(Mono::decorative(palette, title).color(palette.weak).truncate(true)),
        );
    if session.active {
        row = row.child(Badge::decorative(palette, Tone::Accent, t("работает")));
    }
    row.child(Note::decorative(palette, anvil_core::i18n::ago(session.modified)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_depends_on_mode_and_edit_permission() {
        assert_eq!(source_for(true, false, false), Source::Demo);
        assert_eq!(source_for(true, true, false), Source::DemoEmpty);
        assert_eq!(source_for(true, false, true), Source::Demo, "демо не читает диск даже с разрешением");
        assert_eq!(source_for(false, false, true), Source::Real);
        assert_eq!(source_for(false, true, true), Source::Real, "пустой проект — не пустое демо");
        assert_eq!(source_for(false, false, false), Source::Unavailable);
    }

    #[test]
    fn refresh_guards_busy_and_stale_answers() {
        let mut state = State::default();
        let first = state.begin().unwrap();
        assert!(state.begin().is_none(), "второе чтение при занятом не стартует");
        let snap = demo_snapshot(100, false);
        assert!(!state.apply_ok(first + 1, snap.clone()), "протухший ответ не применяется");
        assert!(state.busy && state.snapshot.is_none());
        assert!(state.apply_ok(first, snap.clone()));
        assert!(!state.busy && state.started && !state.unavailable);
        assert_eq!(state.snapshot.as_ref(), Some(&snap));
    }

    #[test]
    fn unavailable_answer_keeps_previous_snapshot() {
        let mut state = State::default();
        let gen = state.begin().unwrap();
        assert!(state.apply_ok(gen, demo_snapshot(100, false)));
        let gen = state.begin().unwrap();
        assert!(state.apply_unavailable(gen));
        assert!(state.unavailable && !state.busy);
        assert_eq!(state.snapshot.as_ref().map(|s| s.plans.len()), Some(2), "прежний снимок остался на экране");
        assert!(!state.apply_unavailable(gen + 1));
    }

    #[test]
    fn demo_snapshots_filled_and_empty() {
        let filled = demo_snapshot(100_000, false);
        assert_eq!(filled.plans.len(), 2);
        assert!(!filled.plans[0].finished && filled.plans[0].failed() == false);
        assert!(filled.plans[1].finished && filled.plans[1].failed());
        assert!(filled.sessions[0].active && filled.sessions[0].modified == 100_000 - 30);
        assert!(filled.sessions[1].title.is_empty());
        assert_eq!(anvil_core::work::visible_plans(&filled, 100_000.0).len(), 2);

        let empty = demo_snapshot(100_000, true);
        assert!(empty.plans.is_empty() && empty.sessions.is_empty() && empty.read == 100_000);
    }
}
