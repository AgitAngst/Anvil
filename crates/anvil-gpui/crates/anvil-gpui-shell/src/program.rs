//! Страница программы GPUI (задача 6.3 OpenSpec `migrate-anvil-desktop`):
//! разделы egui-страницы программы (`crates/anvil/src/ui/page.rs`) —
//! экземпляры, профили запуска, журнал, версии и история запусков.
//! Запуск, остановку, повтор и переключение к окну делает сама оболочка
//! (`run_item`/`stop_item`/`repeat_item`/`switch_item` в `main.rs`), страница
//! только показывает снимки (`runs`, `history`, установки через
//! `anvil_core::installs::scan`) и собирает кнопки. Вне рабочего режима
//! (`can_edit()` ложен) все действия отключены, а выбор профиля не пишется.

use std::collections::HashSet;

use anvil_core::config::Source;
use anvil_core::deck::{Item, Kind, chosen, profiles};
use anvil_core::deck_state::MainAction;
use anvil_core::runs::{End, LogLevel, Run};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Badge, Button, Card, CardTitle, ConfirmDialog, Divider, Dot, FieldRow, IconButton, Mono, Note, Title, Toggle, Tone,
};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Window, div, px};

use super::{ShellView, accent_gpui, col, icon_gpui};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Итог запуска словами и тон точки — как `outcome` на egui-странице.
fn outcome(run: &Run) -> (String, Option<Tone>) {
    let took = run.ended.unwrap_or(run.started) - run.started;
    let code = run.code.map(anvil_core::runs::code_text).unwrap_or_default();
    match run.end {
        End::Running => (
            format!("{} · {}", t("работает"), anvil_core::i18n::uptime(anvil_core::i18n::now() - run.started)),
            Some(Tone::Success),
        ),
        End::Closed => (format!("{} {} · {} {code}", t("закрыт через"), anvil_core::i18n::span(took), t("код")), None),
        End::Crashed => {
            (format!("{} {} · {} {code}", t("упал через"), anvil_core::i18n::span(took), t("код")), Some(Tone::Danger))
        }
        End::Stopped => (format!("{} {}", t("остановлен через"), anvil_core::i18n::span(took)), None),
        End::Lost => (t("закрылся").to_owned(), None),
    }
}

/// Источник запуска одной строкой: «сборка deadbeef», «установлена 0.4.0».
fn run_chip(run: &Run) -> String {
    if run.source.trim().is_empty() {
        return format!("#{}", run.id);
    }
    match run.source.split_once(' ') {
        Some((word, rest)) => {
            let word = anvil_core::i18n::source_word(word);
            if rest.is_empty() { word } else { format!("{word} {rest}") }
        }
        None => anvil_core::i18n::source_word(&run.source),
    }
}

/// Профиль запуска для людей: пустой — «обычный».
fn profile_of_run(run: &Run) -> String {
    if run.profile.is_empty() { t("обычный").to_owned() } else { run.profile.clone() }
}

/// Карточка раздела: заголовок набора и тело одним столбцом.
fn program_card(palette: Palette, id: ElementId, name: String, icon: Icon, body: Div) -> Card {
    Card::at(palette, id, name.clone())
        .child(CardTitle::decorative(palette, icon, name))
        .child(div().h(px(sizes::GAP_Y)))
        .child(body)
}

impl ShellView {
    /// Ручка фокуса controls страницы по строковому ключу: создаётся один раз
    /// и кэшируется — новая ручка каждый кадр теряла бы место в Tab.
    fn program_focus(&mut self, cx: &mut Context<Self>, key: &str) -> FocusHandle {
        self.program_dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Сделать профиль выбранным для предмета и сохранить настройки; при
    /// отказе записи вернуть прежний выбор. Вне рабочего режима — отказ.
    fn program_choose_profile(&mut self, item: &Item, name: &str, cx: &mut Context<Self>) -> bool {
        if !self.can_edit() {
            return false;
        }
        let backup = self.config.deck.profile.clone();
        let changed = anvil_core::navigation::choose_profile(&mut self.config.deck.profile, &item.key, name);
        if changed && !self.save_settings(cx) {
            self.config.deck.profile = backup;
        }
        changed
    }

    /// Остановка не из кода — только после подтверждения: запомнить, кого
    /// останавливаем (текст диалога), и открыть диалог одним состоянием.
    fn program_request_stop(
        &mut self,
        name: String,
        pid: u32,
        service: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit() {
            return;
        }
        self.program_stop = Some((name, pid, service));
        self.program_stop_state.open(window, cx);
        cx.notify();
    }

    /// Страница программы по индексу предмета в `items`: шапка с главным
    /// действием, экземпляры, профили, журнал, версии, история запусков.
    /// Ключа страницы нет (`program_key = None`) — выход: пустой кадр.
    pub(super) fn program_content(&mut self, index: usize, palette: Palette, cx: &mut Context<Self>) -> Div {
        if self.program_key.is_none() {
            return div();
        }
        let Some(item) = self.items.get(index).cloned() else { return div() };
        let editable = self.can_edit();
        let look = self.looks.get(index).cloned().unwrap_or_else(anvil_core::deck_state::Look::quiet);
        let now = anvil_core::i18n::now();
        let bin = item.bin.as_deref().unwrap_or_default();
        let installed_current = self.snapshot.installed.get(bin).and_then(|i| i.current.clone());
        let installed_versions = self.snapshot.versions.get(bin).cloned().unwrap_or_default();
        let installed = installed_current.is_some();
        let presets = self.config.project(&item.project).presets;
        let profile_list = profiles(&item, &presets, installed);
        let chosen_profile = chosen(&profile_list, self.config.deck.profile.get(&item.key).map(String::as_str)).clone();
        // Запуски предмета, свежие первыми, как история на egui-странице.
        let runs: Vec<Run> = self.runs.iter().rev().filter(|r| r.key == item.key).cloned().collect();
        let running: Vec<Run> = runs.iter().filter(|r| r.running()).cloned().collect();
        // Журнал — запуска, выбранного уведомлением о падении, если переход пришёл оттуда;
        // иначе последний запуск предмета, как раньше.
        let last_run = super::desktop_notify::pick_run(&runs, self.desktop_notify_log_run()).cloned();

        let mut page = Self::page_base(palette).text_color(col(palette.text));
        // Назад на Пульт: выход со страницы — `program_key = None`.
        let back_focus = self.program_focus(cx, "back");
        page = page.child(Button::ghost(palette, "shell-program-back", t("Пульт")).focus(back_focus).on_click(
            cx,
            |this, _window, cx| {
                this.program_key = None;
                cx.notify();
            },
        ));

        // Шапка: знак, имя, бейджи состояния и установки, подпись бинарник · проект.
        let mark_color = match item.mark.accent {
            Some(accent) => accent_gpui(accent).swatch(palette.dark).text,
            None => palette.weak,
        };
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(
                div()
                    .w(px(40.0))
                    .h(px(40.0))
                    .flex_none()
                    .rounded(px(sizes::RADIUS_CARD))
                    .bg(col(palette.raised))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon_gpui(item.mark.icon).element(px(20.0), col(mark_color))),
            )
            .child(Title::at(palette, ElementId::from("shell-program-title"), item.name.clone()));
        if look.running.is_some() {
            header = header.child(Badge::decorative(palette, Tone::Success, t("работает")));
        }
        match &installed_current {
            Some(version) => {
                header =
                    header.child(Badge::decorative(palette, Tone::Neutral, format!("{} {version}", t("установлена"))));
            }
            None if !item.is_self() && self.live => {
                header = header.child(Badge::decorative(palette, Tone::Neutral, t("не установлена")));
            }
            None => {}
        }
        if self.history.unseen_crash(&item.key).is_some() {
            header = header.child(Badge::decorative(palette, Tone::Danger, anvil_core::i18n::crashed("")));
        }
        page = page.child(header);
        let sub = format!("{} · {}", item.bin.as_deref().unwrap_or(item.kind.label()), item.project.display());
        page = page.child(Mono::decorative(palette, sub));
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: запуск и сохранение отключены")));
        }

        // Главное действие страницы — как `primary` egui: работает копия с
        // выбранным профилем или чужая копия — «К окну», иначе запуск по виду
        // строки (`look.main` ядра Пульта). Исполнение — методами оболочки.
        #[derive(Clone, Copy, PartialEq)]
        enum MainAct {
            Run(bool),
            Switch,
            None,
        }
        let same_profile_running =
            running.iter().find(|r| r.profile == chosen_profile.name && !r.service).map(|r| r.pid);
        let (main_text, main_act) = if item.is_self() {
            (t("Это окно").to_owned(), MainAct::None)
        } else if same_profile_running.is_some() {
            (format!("{} · {}", t("К окну"), chosen_profile.label()), MainAct::Switch)
        } else if look.running.is_some() && running.is_empty() {
            (t("К окну").to_owned(), MainAct::Switch)
        } else {
            match look.main {
                MainAction::Launch => (format!("{} · {}", t("Запустить"), chosen_profile.label()), MainAct::Run(false)),
                MainAction::FromCode => (t("Собрать и запустить").to_owned(), MainAct::Run(true)),
                MainAction::Focus(_) => (t("К окну").to_owned(), MainAct::Switch),
                MainAction::Journal => (t("Журнал").to_owned(), MainAct::None),
                MainAction::Install | MainAction::Editor | MainAction::Nothing => {
                    let text =
                        if look.hint.is_empty() { t("Недоступно").to_owned() } else { look.hint.clone() };
                    (text, MainAct::None)
                }
            }
        };
        let enter_profile = match main_act {
            MainAct::Run(_) => Some(chosen_profile.name.clone()),
            _ => None,
        };

        let mut actions = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        let main_focus = self.program_focus(cx, "main");
        actions = actions.child(
            Button::primary_at(palette, ElementId::from("shell-program-main"), main_text.clone())
                .label(main_text)
                .disabled(!editable || matches!(main_act, MainAct::None))
                .focus(main_focus)
                .on_click(cx, move |this, _window, cx| {
                    if !this.can_edit() {
                        return;
                    }
                    match main_act {
                        MainAct::Run(from_code) => this.run_item(index, from_code, false, cx),
                        MainAct::Switch => match same_profile_running {
                            Some(pid) => this.switch_instance(index, pid, cx),
                            None => this.switch_item(index, cx),
                        },
                        MainAct::None => {}
                    }
                }),
        );
        // Работает другая копия, а главное действие — не «К окну»: её окно рядом.
        if look.running.is_some() && !matches!(main_act, MainAct::Switch) {
            let focus = self.program_focus(cx, "switch");
            actions = actions.child(
                Button::secondary(palette, "shell-program-switch", t("К окну"))
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        if this.can_edit() {
                            this.switch_item(index, cx);
                        }
                    }),
            );
        }
        // Отдельное действие «Запустить из кода», когда главная кнопка — не оно.
        if item.kind == Kind::Rust && !item.is_self() && main_act != MainAct::Run(true) {
            let focus = self.program_focus(cx, "from-code");
            actions = actions.child(
                Button::ghost(palette, "shell-program-from-code", t("Запустить из кода"))
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        if this.can_edit() {
                            this.run_item(index, true, false, cx);
                        }
                    }),
            );
        }
        // Повтор: работает своя сборка из кода — пересобрать и перезапустить,
        // иначе после закончившегося запуска — запустить снова последним профилем.
        let rebuild = self.history.running_from_code(&item.key).is_some();
        if rebuild || (last_run.is_some() && running.is_empty()) {
            let label = if rebuild {
                t("Пересобрать и перезапустить")
            } else {
                t("Запустить снова")
            };
            let focus = self.program_focus(cx, "repeat");
            actions = actions.child(
                Button::secondary(palette, "shell-program-repeat", label).disabled(!editable).focus(focus).on_click(
                    cx,
                    move |this, _window, cx| {
                        if this.can_edit() {
                            this.repeat_item(index, cx);
                        }
                    },
                ),
            );
        }
        // Остановка в шапке: своя сборка — сразу, чужая или установленная — с подтверждением.
        if let Some((pid, _started)) = look.running {
            let tracked = running.iter().find(|r| r.pid == pid);
            let own = look.own || tracked.is_some_and(|r| r.from_code);
            let service = tracked.is_some_and(|r| r.service) || self.history.service_of(pid);
            let name = item.name.clone();
            let (label, id, focus_key) = if own {
                (t("Остановить"), "shell-program-stop", "stop")
            } else {
                (t("Остановить…"), "shell-program-stop-ask", "stop-ask")
            };
            let focus = self.program_focus(cx, focus_key);
            actions = actions.child(Button::secondary(palette, id, label).disabled(!editable).focus(focus).on_click(
                cx,
                move |this, window, cx| {
                    if !this.can_edit() {
                        return;
                    }
                    if own && !this.force_pending(pid) {
                        this.stop_instance(index, pid, cx);
                    } else {
                        this.program_request_stop(name.clone(), pid, service, window, cx);
                    }
                },
            ));
        }
        page = page.child(actions);
        if !look.hint.is_empty() && matches!(main_act, MainAct::None) {
            page = page.child(Note::decorative(palette, look.hint.clone()));
        }

        // Экземпляры: работающие запуски из Anvil и одна копия не из Anvil,
        // если снимок её видит, а история — нет. К окну — переключение,
        // остановка своя — сразу, чужая — через подтверждение на этой странице.
        let mut inst_body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let tracked_pids: HashSet<u32> = running.iter().map(|r| r.pid).collect();
        let mut any_instance = false;
        for (n, run) in running.iter().enumerate() {
            if any_instance {
                inst_body = inst_body.child(Divider::new(palette));
            }
            any_instance = true;
            let own = run.from_code;
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Dot::decorative(palette, Tone::Success))
                .child(Mono::decorative(palette, format!("PID {}", run.pid)))
                .child(div().child(profile_of_run(run)))
                .child(Badge::decorative(palette, Tone::Neutral, run_chip(run)));
            let pid = run.pid;
            if !run.service {
                let focus = self.program_focus(cx, &format!("instance-switch-{n}"));
                row = row.child(
                    IconButton::at(
                        palette,
                        ElementId::named_usize("shell-program-instance-switch", n),
                        Icon::Window,
                        t("К окну"),
                    )
                    .tooltip(t("К окну"))
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        if this.can_edit() {
                            this.switch_instance(index, pid, cx);
                        }
                    }),
                );
            }
            let stop_label = if own { t("Остановить") } else { t("Остановить…") };
            let focus = self.program_focus(cx, &format!("instance-stop-{n}"));
            let run_name = run.name.clone();
            let (pid, service) = (run.pid, run.service);
            row = row.child(
                IconButton::at(
                    palette,
                    ElementId::named_usize("shell-program-instance-stop", n),
                    Icon::Stop,
                    stop_label,
                )
                .tooltip(stop_label)
                .disabled(!editable)
                .focus(focus)
                .on_click(cx, move |this, window, cx| {
                    if !this.can_edit() {
                        return;
                    }
                    if own && !this.force_pending(pid) {
                        this.stop_instance(index, pid, cx);
                    } else {
                        this.program_request_stop(run_name.clone(), pid, service, window, cx);
                    }
                }),
            );
            let uptime = format!("{} · {}", t("работает"), anvil_core::i18n::uptime(now - run.started));
            row = row.child(div().flex_1().min_w(px(0.0)).child(Note::decorative(palette, uptime)));
            inst_body = inst_body.child(row);
        }
        if let Some((pid, started)) = look.running.filter(|(pid, _)| !tracked_pids.contains(pid)) {
            if any_instance {
                inst_body = inst_body.child(Divider::new(palette));
            }
            any_instance = true;
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Dot::decorative(palette, Tone::Success))
                .child(Mono::decorative(palette, format!("PID {pid}")));
            let chip_text = match &look.chip.1 {
                Some(mono) if !look.chip.0.is_empty() => format!("{} {mono}", look.chip.0),
                _ => look.chip.0.clone(),
            };
            if !chip_text.is_empty() {
                row = row.child(Badge::decorative(palette, Tone::Neutral, chip_text));
            }
            let state_text = match started {
                Some(started) => format!("{} · {}", t("работает"), anvil_core::i18n::uptime(now - started)),
                None => look.state.clone(),
            };
            row = row.child(div().flex_1().min_w(px(0.0)).child(Note::decorative(palette, state_text)));
            let focus = self.program_focus(cx, "instance-switch-untracked");
            row = row.child(
                IconButton::at(
                    palette,
                    ElementId::from("shell-program-instance-switch-untracked"),
                    Icon::Window,
                    t("К окну"),
                )
                .tooltip(t("К окну"))
                .disabled(!editable)
                .focus(focus)
                .on_click(cx, move |this, _window, cx| {
                    if this.can_edit() {
                        this.switch_instance(index, pid, cx);
                    }
                }),
            );
            inst_body = inst_body.child(row);
        }
        if !any_instance {
            let text = if self.live {
                t("не запущен").to_owned()
            } else if look.state.is_empty() {
                t("Состояние неизвестно").to_owned()
            } else {
                look.state.clone()
            };
            inst_body = inst_body.child(Note::decorative(palette, text));
        }
        page = page.child(program_card(
            palette,
            ElementId::from("shell-program-instances"),
            t("Экземпляры").to_owned(),
            Icon::Window,
            inst_body,
        ));

        // Профили запуска: выбранный — точка и подпись кнопки, запуск профиля
        // запоминает его выбранным (как `launch_profile` в egui), работающий —
        // «К окну» и остановка, своя сборка без подтверждения.
        let mut prof_body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let chosen_name = self.config.deck.profile.get(&item.key).cloned().unwrap_or_default();
        for (n, profile) in profile_list.iter().enumerate() {
            if n > 0 {
                prof_body = prof_body.child(Divider::new(palette));
            }
            let selected = profile.name == chosen_name;
            let last = runs.iter().find(|r| r.profile == profile.name);
            let running_run = last.filter(|r| r.running());
            let mut block = div().flex().flex_col().gap(px(sizes::GAP_Y));
            let mut row = div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(Dot::decorative(palette, if selected { Tone::Accent } else { Tone::Neutral }));
            let choose_name = profile.name.clone();
            let item_for_choose = item.clone();
            let label = profile.label();
            let focus = self.program_focus(cx, &format!("profile-choose-{n}"));
            row = row.child(
                Button::ghost_at(palette, ElementId::named_usize("shell-program-profile-choose", n), label.clone())
                    .label(label)
                    .disabled(!editable)
                    .focus(focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.program_choose_profile(&item_for_choose, &choose_name, cx);
                    }),
            );
            let args_text = if profile.args.trim().is_empty() {
                t("без аргументов").to_owned()
            } else {
                profile.args.clone()
            };
            row = row
                .child(div().flex_1().min_w(px(0.0)).child(Mono::decorative(palette, args_text).color(palette.weak)));
            match running_run {
                Some(run) => {
                    let pid = run.pid;
                    let own = run.from_code;
                    if !run.service {
                        let focus = self.program_focus(cx, &format!("profile-switch-{n}"));
                        row = row.child(
                            IconButton::at(
                                palette,
                                ElementId::named_usize("shell-program-profile-switch", n),
                                Icon::Window,
                                t("К окну"),
                            )
                            .tooltip(t("К окну"))
                            .disabled(!editable)
                            .focus(focus)
                            .on_click(cx, move |this, _window, cx| {
                                if this.can_edit() {
                                    this.switch_instance(index, pid, cx);
                                }
                            }),
                        );
                    }
                    let stop_label = if own { t("Остановить") } else { t("Остановить…") };
                    let focus = self.program_focus(cx, &format!("profile-stop-{n}"));
                    let run_name = run.name.clone();
                    let (pid, service) = (run.pid, run.service);
                    row = row.child(
                        IconButton::at(
                            palette,
                            ElementId::named_usize("shell-program-profile-stop", n),
                            Icon::Stop,
                            stop_label,
                        )
                        .tooltip(stop_label)
                        .disabled(!editable)
                        .focus(focus)
                        .on_click(cx, move |this, window, cx| {
                            if !this.can_edit() {
                                return;
                            }
                            if own && !this.force_pending(pid) {
                                this.stop_instance(index, pid, cx);
                            } else {
                                this.program_request_stop(run_name.clone(), pid, service, window, cx);
                            }
                        }),
                    );
                }
                None => {
                    let from_code = profile.source == Source::Code;
                    let hint = if enter_profile.as_deref() == Some(profile.name.as_str()) {
                        format!("{} · Enter", t("Запустить"))
                    } else {
                        t("Запустить").to_owned()
                    };
                    let run_name = profile.name.clone();
                    let item_for_run = item.clone();
                    let focus = self.program_focus(cx, &format!("profile-run-{n}"));
                    row = row.child(
                        IconButton::at(
                            palette,
                            ElementId::named_usize("shell-program-profile-run", n),
                            Icon::Play,
                            hint.clone(),
                        )
                        .tooltip(hint)
                        .disabled(!editable)
                        .focus(focus)
                        .on_click(cx, move |this, _window, cx| {
                            if !this.can_edit() {
                                return;
                            }
                            this.program_choose_profile(&item_for_run, &run_name, cx);
                            this.run_item(index, from_code, false, cx);
                        }),
                    );
                }
            }
            block = block.child(row);
            // Вторая строка профиля: источник копии и состояние последнего запуска с ним.
            let chip_text = match running_run {
                Some(run) => run_chip(run),
                None if profile.source == Source::Installed => match &installed_current {
                    Some(version) => format!("{} {version}", t("установлена")),
                    None => t("не установлена").to_owned(),
                },
                None => match item.bin.as_deref().and_then(|bin| self.snapshot.built.get(bin)) {
                    Some(label) => format!("{} {label}", t("сборка")),
                    None => t("не собран").to_owned(),
                },
            };
            let mut sub = div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).pl(px(18.0));
            if !chip_text.is_empty() {
                sub = sub.child(Badge::decorative(palette, Tone::Neutral, chip_text));
            }
            match (running_run, last) {
                (Some(run), _) => {
                    let text = format!(
                        "{} · PID {} · {}",
                        t("работает"),
                        run.pid,
                        anvil_core::i18n::uptime(now - run.started)
                    );
                    sub = sub.child(Dot::decorative(palette, Tone::Success)).child(div().child(text));
                }
                (None, Some(run)) if run.end == End::Crashed => {
                    let took = run.ended.unwrap_or(run.started) - run.started;
                    let ended = run.ended.unwrap_or(run.started);
                    let code = run.code.map(anvil_core::runs::code_text).unwrap_or_default();
                    let text = format!("{} · {} {code}", anvil_core::i18n::crashed_at(ended, took), t("код"));
                    sub = sub.child(Dot::decorative(palette, Tone::Danger)).child(div().child(text));
                }
                _ => {
                    sub = sub.child(Note::decorative(palette, t("не запущен")));
                }
            }
            block = block.child(sub);
            prof_body = prof_body.child(block);
        }
        prof_body = prof_body.child(Note::decorative(palette, t("Главная кнопка запускает выбранный профиль")));
        page = page.child(program_card(
            palette,
            ElementId::from("shell-program-profiles"),
            t("Профили запуска").to_owned(),
            Icon::Play,
            prof_body,
        ));

        // Журнал выбранного запуска (последнего или из уведомления) — хвост его файла вывода
        // (`runs::tail`): строки по уровню, фильтр «только ошибки и предупреждения» рядом.
        // Вывод не писался — прежний чужой журнал не показываем.
        let mut log_body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let last_log = last_run.as_ref().and_then(|r| r.log.clone());
        match &last_run {
            None => {
                log_body = log_body.child(Note::decorative(palette, t("Журнала ещё нет: его пишет запуск из Anvil")));
            }
            Some(_) if last_log.is_none() => {
                log_body = log_body.child(Note::decorative(palette, t("Вывод последнего запуска не писался в файл.")));
            }
            Some(_) => {
                let log_path_text = last_log.as_deref().map_or_else(String::new, |p| p.display().to_string());
                let toggle_focus = self.program_focus(cx, "log-errors");
                log_body = log_body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .child(Mono::decorative(palette, log_path_text).color(palette.weak).truncate(true)),
                        )
                        .child(
                            Toggle::new(
                                palette,
                                "shell-program-log-errors",
                                t("Только ошибки и предупреждения"),
                                self.program_log_errors,
                            )
                            .focus(toggle_focus)
                            .on_click(cx, |this, _window, cx| {
                                this.program_log_errors = !this.program_log_errors;
                                cx.notify();
                            }),
                        ),
                );
                let lines = last_log.as_deref().map(|p| anvil_core::runs::tail(p, 200)).unwrap_or_default();
                let shown: Vec<&String> = lines
                    .iter()
                    .filter(|line| {
                        !self.program_log_errors
                            || matches!(anvil_core::runs::log_level(line), LogLevel::Error | LogLevel::Warn)
                    })
                    .collect();
                if shown.is_empty() {
                    let text = if lines.is_empty() {
                        t("Вывода пока нет.")
                    } else {
                        t("Под фильтр ничего не попало.")
                    };
                    log_body = log_body.child(Note::decorative(palette, text));
                } else {
                    let mut log_box = div()
                        .id(ElementId::from("shell-program-log"))
                        .w_full()
                        .max_h(px(320.0))
                        .overflow_y_scroll()
                        .rounded(px(sizes::RADIUS_CONTROL))
                        .bg(col(palette.field))
                        .px(px(12.0))
                        .py(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0));
                    for line in shown {
                        let color = match anvil_core::runs::log_level(line) {
                            LogLevel::Error => palette.danger,
                            LogLevel::Warn => palette.warning,
                            LogLevel::Debug => palette.weak,
                            LogLevel::Info | LogLevel::Plain => palette.text,
                        };
                        let text = if line.is_empty() { " ".to_owned() } else { line.clone() };
                        log_box = log_box.child(Mono::decorative(palette, text).color(color));
                    }
                    log_body = log_body.child(log_box);
                }
            }
        }
        page = page.child(program_card(
            palette,
            ElementId::from("shell-program-log-card"),
            t("Журнал").to_owned(),
            Icon::Terminal,
            log_body,
        ));

        // Версии: установлена и текущая, все установленные версии (свежие
        // первыми — как отдаёт `installs::scan`), сборка из кода по снимку.
        let mut ver_body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let mut installed_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        match &installed_current {
            Some(version) => {
                installed_row = installed_row
                    .child(Mono::decorative(palette, version.clone()).color(palette.text))
                    .child(Badge::decorative(palette, Tone::Neutral, t("текущая")));
            }
            None => {
                installed_row = installed_row.child(Note::decorative(palette, t("не установлена")));
            }
        }
        ver_body = ver_body.child(FieldRow::decorative(palette, t("Установлена")).child(installed_row));
        let mut versions_row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        if installed_versions.is_empty() && installed_current.is_none() {
            versions_row = versions_row.child(Note::decorative(palette, t("не установлена")));
        } else {
            for (version, at) in &installed_versions {
                versions_row = versions_row
                    .child(Mono::decorative(palette, version.clone()).color(palette.text))
                    .child(Note::decorative(palette, anvil_core::i18n::date(*at)));
                if installed_current.as_deref() == Some(version.as_str()) {
                    versions_row = versions_row.child(Badge::decorative(palette, Tone::Neutral, t("текущая")));
                }
            }
            if installed_versions.is_empty() {
                // Снимок знает текущую версию, список всех — нет: не выдумываем.
                versions_row = versions_row.child(Note::decorative(palette, t("неизвестно")));
            }
        }
        ver_body = ver_body.child(FieldRow::decorative(palette, t("Все версии")).child(versions_row));
        let mut build_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        match item.bin.as_deref().and_then(|bin| self.snapshot.built.get(bin)) {
            Some(label) => {
                build_row = build_row.child(Mono::decorative(palette, label.clone()).color(palette.text));
            }
            None => {
                build_row = build_row.child(Note::decorative(palette, t("не собрана")));
            }
        }
        ver_body = ver_body.child(FieldRow::decorative(palette, t("Сборка")).child(build_row));
        page = page.child(program_card(
            palette,
            ElementId::from("shell-program-version"),
            t("Версия").to_owned(),
            Icon::Package,
            ver_body,
        ));

        // История запусков предмета: последние 30, свежие первыми.
        let mut hist_body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        if runs.is_empty() {
            hist_body = hist_body.child(Note::decorative(palette, t("Запусков ещё не было"))).child(Note::decorative(
                palette,
                t("Здесь появятся запуски из Anvil: когда, с каким профилем и чем кончились."),
            ));
        } else {
            for (n, run) in runs.iter().take(30).enumerate() {
                if n > 0 {
                    hist_body = hist_body.child(Divider::new(palette));
                }
                let when = format!("{} {}", anvil_core::i18n::date(run.started), anvil_core::i18n::clock(run.started));
                let (text, tone) = outcome(run);
                let mut row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Mono::decorative(palette, when).color(palette.weak))
                    .child(div().child(profile_of_run(run)))
                    .child(Badge::decorative(palette, Tone::Neutral, run_chip(run)));
                if let Some(tone) = tone {
                    row = row.child(Dot::decorative(palette, tone));
                }
                row = row.child(div().flex_1().min_w(px(0.0)).child(div().child(text)));
                if run.running() && !run.service {
                    let pid = run.pid;
                    let focus = self.program_focus(cx, &format!("history-switch-{n}"));
                    row = row.child(
                        Button::ghost_at(
                            palette,
                            ElementId::named_usize("shell-program-history-switch", n),
                            t("К окну"),
                        )
                        .disabled(!editable)
                        .focus(focus)
                        .on_click(cx, move |this, _window, cx| {
                            if this.can_edit() {
                                this.switch_instance(index, pid, cx);
                            }
                        }),
                    );
                }
                hist_body = hist_body.child(row);
            }
            if runs.len() >= 30 {
                hist_body = hist_body.child(Note::decorative(palette, t("Показаны последние 30 запусков.")));
            }
        }
        page = page.child(program_card(
            palette,
            ElementId::from("shell-program-history"),
            format!("{} · {}", t("Запуски"), runs.len()),
            Icon::Clock,
            hist_body,
        ));

        // Подтверждение остановки чужой или установленной копии: пункты те же,
        // что в egui (`stop_line`, вопрос про принудительную остановку).
        page
    }

    fn force_pending(&self, pid: u32) -> bool {
        self.runtime_force.is_some_and(|(target, _)| target == pid)
    }

    pub(super) fn stop_overlay(&mut self, mut page: Div, palette: Palette, cx: &mut Context<Self>) -> Div {
        if self.program_stop_state.is_open()
            && let Some((name, pid, service)) = self.program_stop.clone()
        {
            let force = self.force_pending(pid);
            let label =
                if force { t("Остановить принудительно") } else { t("Остановить") };
            let heading = format!("{label} {name}?");
            let stop_line = anvil_core::i18n::stop_line(service, &name, pid);
            let secs = u64::from(self.config.runs.force_after.clamp(1, 300));
            let lines = if force {
                [format!("{name} · PID {pid}"), format!("{name} {}", anvil_core::i18n::force_question(secs))]
            } else {
                [stop_line, anvil_core::i18n::ask_before_force(secs)]
            };
            let focus_close = self.program_focus(cx, "stop-close");
            let focus_cancel = self.program_focus(cx, "stop-cancel");
            let focus_confirm = self.program_focus(cx, "stop-confirm");
            page = page.child(
                ConfirmDialog::at(palette, self.lang(), ElementId::from("shell-program-stop"), heading, label, true)
                    .state(self.program_stop_state.clone())
                    .lines(lines)
                    .focus_close(focus_close)
                    .focus_cancel(focus_cancel)
                    .focus_confirm(focus_confirm)
                    .on_confirm(cx, move |this, _window, cx| {
                        this.program_stop = None;
                        if this.can_edit()
                            && force == this.force_pending(pid)
                            && let Some(index) =
                                this.items.iter().position(|i| Some(&i.key) == this.program_key.as_ref())
                        {
                            this.stop_instance(index, pid, cx);
                        }
                    })
                    .on_cancel(cx, |this, _window, cx| {
                        if let Some((_, pid, _)) = &this.program_stop {
                            this.cancel_force(*pid);
                        }
                        this.program_stop = None;
                        cx.notify();
                    })
                    .on_close(cx, |this, _window, cx| {
                        if let Some((_, pid, _)) = &this.program_stop {
                            this.cancel_force(*pid);
                        }
                        this.program_stop = None;
                        cx.notify();
                    }),
            );
        }
        page
    }
}
