//! Машины и маршрутизация операций. Подключение начинается только по действию владельца.
use super::*;
use anvil_core::i18n::t;
use anvil_core::machine::{Machine, Seen};
use anvil_core::servers::{self as engine, Job};
use anvil_gpui::choice::{TabOption, Tabs};

pub(super) struct Ui {
    selected: Option<String>,
    module: Option<(String, Option<String>)>,
    focus: HashMap<String, FocusHandle>,
    _events: Task<()>,
}

fn tone(value: engine::Tone) -> Tone {
    match value {
        engine::Tone::Danger => Tone::Danger,
        engine::Tone::Warning => Tone::Warning,
        engine::Tone::Accent => Tone::Accent,
        engine::Tone::Success => Tone::Success,
        engine::Tone::Neutral => Tone::Neutral,
    }
}

fn examples() -> Vec<Machine> {
    let checked = anvil_core::i18n::now() - 120;
    vec![
        Machine {
            id: "demo-east".into(),
            name: "East".into(),
            host: "east.example.invalid".into(),
            arch: "x86_64".into(),
            checked,
            fingerprint: "SHA256:DEMO".into(),
            modules: vec![Seen {
                module: "ampulse".into(),
                running: Some(true),
                version: Some("0.3.0".into()),
                checked,
                ..Default::default()
            }],
            ..Default::default()
        },
        Machine {
            id: "demo-west".into(),
            name: "West".into(),
            host: "west.example.invalid".into(),
            ..Default::default()
        },
    ]
}

fn unique(machines: &[Machine], id: &str) -> bool {
    !id.trim().is_empty() && machines.iter().filter(|m| m.id == id).count() == 1
}

impl ShellView {
    pub(super) fn server_init(cx: &mut Context<Self>) -> (engine::State, Ui) {
        let (tx, rx) = async_channel::bounded(1);
        let engine = engine::State::builtin(std::sync::Arc::new(move || {
            let _ = tx.try_send(());
        }));
        let events = cx.spawn(async move |weak, cx| {
            while rx.recv().await.is_ok() {
                if weak
                    .update(cx, |view, cx| {
                        let result = view.servers.poll(&mut view.config.servers);
                        if result.save {
                            view.save_settings(cx);
                        }
                        for (message, kind) in result.toasts {
                            view.push_toast(message, tone(kind), cx);
                        }
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        (engine, Ui { selected: None, module: None, focus: HashMap::new(), _events: events })
    }

    pub(super) fn server_load(&mut self) {
        self.servers.runtime.clear();
        self.server_ui.module = None;
        self.server_tab = 0;
        self.server_console = Default::default();
        if let Some(path) = self.working_path().or_else(|| self.config_path.clone()) {
            self.servers.reload(&path);
        } else if !self.inputs.is_empty() {
            self.config.servers = examples();
        }
        self.server_ui.selected = self.server_machine().map(|m| m.id);
    }

    pub(super) fn server_machine(&self) -> Option<Machine> {
        self.config
            .servers
            .iter()
            .find(|m| Some(&m.id) == self.server_ui.selected.as_ref())
            .or_else(|| self.config.servers.first())
            .cloned()
    }

    pub(super) fn server_select(&mut self, id: String, cx: &mut Context<Self>) {
        if self.server_ui.selected.as_ref() != Some(&id) {
            self.server_ui.selected = Some(id);
            self.server_ui.module = None;
            self.server_tab = 0;
            self.server_console = Default::default();
        }
        cx.notify();
    }

    pub(super) fn server_pick(&mut self, module: String, instance: Option<String>, cx: &mut Context<Self>) {
        self.server_ui.module = Some((module, instance));
        cx.notify();
    }

    fn visible_modules(&self, machine: &Machine) -> Vec<Seen> {
        machine
            .modules
            .iter()
            .filter(|m| self.servers.shown(&m.module, self.config.show_hidden_modules))
            .cloned()
            .collect()
    }

    pub(super) fn server_module(&self) -> Option<Seen> {
        let list = self.visible_modules(&self.server_machine()?);
        list.iter()
            .find(|m| {
                self.server_ui.module.as_ref().is_some_and(|(id, instance)| m.module == *id && m.instance == *instance)
            })
            .or_else(|| list.first())
            .cloned()
    }

    pub(super) fn server_manifest(&self, id: &str) -> Option<anvil_servers::Manifest> {
        let entry = self.servers.registry.get(id, self.config.show_hidden_modules)?;
        let mut manifest = entry.manifest.clone();
        if matches!(entry.origin, anvil_servers::registry::Origin::Builtin(_)) {
            for label in
                manifest.form.iter_mut().map(|f| &mut f.label).chain(manifest.actions.iter_mut().map(|a| &mut a.label))
            {
                *label = match label.as_str() {
                    "Порт" => t("Порт"),
                    "Перезапустить" => t("Перезапустить"),
                    "Журнал (последние 100 строк)" => t("Журнал (последние 100 строк)"),
                    "Внешний адрес (IP или имя), если сервер не определит его сам" => {
                        t("Внешний адрес (IP или имя), если сервер не определит его сам")
                    }
                    _ => continue,
                }
                .to_owned();
            }
        }
        Some(manifest)
    }

    pub(super) fn server_start(&mut self, id: &str, job: Job, cx: &mut Context<Self>) -> bool {
        if !self.can_edit() || !unique(&self.config.servers, id) {
            return false;
        }
        let Some(machine) = self.server_machine().filter(|m| m.id == id) else { return false };
        // У ядра одно место для вопроса доверия: второй ответ не должен затереть первый.
        if self.servers.any_busy() || self.servers.prompt.is_some() || self.servers.reopen.is_some() {
            self.push_toast(t("Подождите: на машине идёт работа.").into(), Tone::Warning, cx);
            return false;
        }
        let started = self.servers.start(&machine, job, self.config.show_hidden_modules);
        if !started {
            self.push_toast(t("Не получилось").into(), Tone::Danger, cx);
        }
        cx.notify();
        started
    }

    fn machine_focus(&mut self, key: &str, cx: &mut Context<Self>) -> FocusHandle {
        self.server_ui.focus.entry(key.into()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    pub(super) fn server_page(&mut self, p: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let busy = self.servers.any_busy();
        let mut page = Self::page_base(p).child(Title::decorative(p, self.route.name()));
        if !editable {
            page = page.child(Note::decorative(p, t("Для подключения откройте рабочий профиль.")));
        }
        let selected = self.server_machine();
        let mut list = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .w(px(210.))
            .flex_none()
            .child(SectionLabel::new(p, "machines-heading", t("Машины")))
            .child(
                Button::secondary(p, "machine-add", t("Новый сервер…"))
                    .disabled(!editable || busy)
                    .focus(self.machine_focus("add", cx))
                    .on_click(cx, |this, w, cx| this.server_edit(None, w, cx)),
            );
        for (index, m) in self.config.servers.clone().into_iter().enumerate() {
            let runtime = self.servers.runtime(&m.id);
            let failed = runtime.is_some_and(|r| r.error.is_some());
            let kind = engine::machine_tone(
                &m,
                |s| !self.servers.shown(&s.module, self.config.show_hidden_modules),
                failed,
                self.servers.busy(&m.id),
            );
            let subtitle = format!("{} · {}", m.target(), self.visible_modules(&m).len());
            let focus = self.machine_focus(&format!("machine-{index}"), cx);
            list = list
                .child(
                    NavItem::at(p, ElementId::named_usize("server-machine", index), m.name.clone(), tone(kind))
                        .label(m.name.clone())
                        .focus(focus)
                        .selected(selected.as_ref().is_some_and(|s| s.id == m.id))
                        .on_click(cx, move |this, _, cx| this.server_select(m.id.clone(), cx)),
                )
                .child(div().truncate().child(Note::decorative(p, subtitle)));
        }
        let layout = div().flex().flex_row().flex_wrap().gap(px(sizes::GAP_CARDS)).child(list);
        let Some(m) = selected else {
            return page
                .child(layout.child(Note::decorative(p, t("Машин пока нет. Добавьте адрес, логин и способ входа."))));
        };
        let disabled = !editable || busy || !unique(&self.config.servers, &m.id);
        let no_modules = self.servers.registry.modules(self.config.show_hidden_modules).next().is_none();
        let mut detail = div().flex().flex_col().flex_1().min_w(px(320.)).gap(px(sizes::GAP_Y));
        let runtime = self.servers.runtime(&m.id);
        let status = if let Some(label) = runtime.and_then(|r| r.busy) {
            label
        } else if runtime.is_some_and(|r| r.error.is_some()) {
            t("Ошибка")
        } else if m.fingerprint.is_empty() {
            t("Ключ не подтверждён")
        } else if m.checked == 0 {
            t("Не проверена")
        } else {
            t("Проверена")
        };
        let mut summary = format!("{} · {status}", m.target());
        if !m.arch.is_empty() {
            summary.push_str(&format!(" · {}", m.arch));
        }
        if m.checked > 0 {
            summary.push_str(&format!(" · {}", anvil_core::i18n::ago(m.checked)));
        }
        detail = detail.child(Title::decorative(p, m.name.clone())).child(Note::decorative(p, summary));
        if let Some(error) = runtime.and_then(|r| r.error.as_ref()) {
            detail = detail.child(Note::decorative(p, anvil_servers::redact::mask(error)));
        }
        let id = m.id.clone();
        let install = m.clone();
        let edit = m.clone();
        let buttons = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .gap(px(sizes::GAP_X))
            .child(
                Button::primary(p, "machine-check", t("Проверить"))
                    .disabled(disabled)
                    .focus(self.machine_focus("check", cx))
                    .on_click(cx, move |this, _, cx| {
                        this.server_start(&id, Job::Check, cx);
                    }),
            )
            .child(
                Button::secondary(p, "machine-install", t("Поставить сервер…"))
                    .disabled(disabled || no_modules)
                    .focus(self.machine_focus("install", cx))
                    .on_click(cx, move |this, w, cx| this.server_install_begin(install.clone(), None, w, cx)),
            )
            .child(
                Button::ghost(p, "machine-edit", t("Изменить…"))
                    .disabled(disabled)
                    .focus(self.machine_focus("edit", cx))
                    .on_click(cx, move |this, w, cx| this.server_edit(Some(edit.clone()), w, cx)),
            )
            .child(
                Button::ghost(p, "machine-remove", t("Убрать из списка…"))
                    .disabled(disabled)
                    .focus(self.machine_focus("remove", cx))
                    .on_click(cx, move |this, w, cx| this.server_remove(m.clone(), w, cx)),
            );
        detail = detail.child(buttons);
        if no_modules {
            detail = detail.child(Note::decorative(
                p,
                t("Нет ни одного модуля: положите манифест в папку modules (Настройки → Кузница → Серверы)."),
            ));
        }
        let tabs = [t("Обзор"), t("Обслуживание"), t("Журнал"), t("Консоль")];
        let focus = (0..tabs.len()).map(|i| self.machine_focus(&format!("tab-{i}"), cx)).collect();
        detail = detail.child(
            Tabs::new(p, "server-tabs", t("Серверы"), tabs.into_iter().map(TabOption::new).collect(), self.server_tab)
                .focus_handles(focus)
                .on_select(cx, |this, index, _, cx| {
                    this.server_tab = index;
                    cx.notify();
                }),
        );
        if matches!(self.server_tab, 1 | 2)
            && let Some(machine) = self.server_machine()
        {
            let modules = self.visible_modules(&machine);
            let selected = self.server_module();
            if modules.len() > 1 {
                let mut picker = div().flex().flex_row().flex_wrap().gap(px(sizes::GAP_X));
                for (i, s) in modules.into_iter().enumerate() {
                    let label = format!("{} {}", s.module, s.instance_name());
                    picker = picker.child(
                        Button::secondary_at(p, ElementId::named_usize("server-instance", i), label)
                            .disabled(selected.as_ref() == Some(&s))
                            .focus(self.machine_focus(&format!("instance-{i}"), cx))
                            .on_click(cx, move |this, _, cx| {
                                this.server_pick(s.module.clone(), s.instance.clone(), cx)
                            }),
                    );
                }
                detail = detail.child(picker);
            }
        }
        let body = match self.server_tab {
            1 => self.server_actions(p, window, cx),
            2 => self.server_journal(p, window, cx),
            3 => self.server_console(p, window, cx),
            _ => self.server_overview(p, window, cx),
        };
        page.child(layout.child(detail.child(body).child(self.server_log(p, window, cx))))
    }

    pub(super) fn server_overlays(&mut self, root: Div, p: Palette, w: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.any_dialog_open() {
            if let Some(prompt) = self.servers.prompt.take() {
                if self.can_edit() {
                    self.server_prompt(prompt, w, cx);
                }
            } else if let Some(form) = self.servers.reopen.take()
                && self.can_edit()
            {
                self.goto(Route::ForgeServers, cx);
                self.server_select(form.machine.clone(), cx);
                self.server_install_reopen(form, w, cx);
            }
        }
        let root = self.server_machines_overlay(root, p, w, cx);
        let root = self.server_install_overlay(root, p, w, cx);
        let root = self.server_actions_overlay(root, p, w, cx);
        let root = self.server_console_overlay(root, p, w, cx);
        self.server_prompts_overlay(root, p, w, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_machine_states_match_the_shared_engine_without_connecting() {
        let engine = engine::State::builtin(std::sync::Arc::new(|| {}));
        let machines = examples();
        assert!(engine.registry.get(&machines[0].modules[0].module, false).is_some());
        for (idx, failed, busy, expected) in [
            (0, false, false, Tone::Success),
            (1, false, false, Tone::Neutral),
            (0, true, false, Tone::Danger),
            (0, true, true, Tone::Accent),
        ] {
            let state = engine::machine_tone(&machines[idx], |s| !engine.shown(&s.module, false), failed, busy);
            assert_eq!(tone(state), expected);
        }
        assert!(!engine.any_busy());
        assert!(engine.runtime.is_empty());
    }
    #[test]
    fn ambiguous_machine_cannot_be_targeted() {
        let mut machines = examples();
        assert!(unique(&machines, "demo-east"));
        machines.push(machines[0].clone());
        assert!(!unique(&machines, "demo-east"));
        assert!(!unique(&machines, ""));
        assert!(!unique(&machines, "absent"));
    }
}
