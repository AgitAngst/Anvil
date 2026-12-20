//! «Парк серверов» GPUI (задача 7.6 OpenSpec `migrate-anvil-desktop`):
//! экран egui `ui/fleet.rs` поверх общей логики `anvil_core::fleet`
//! (проверка порта/адреса, разбор версии, запуск записанных команд).
//! Рабочие операции — только при `can_edit()` (рабочий профиль): добавление и
//! удаление записей пишутся через `save_settings`, команды обновления/отката
//! запускаются в фоне и только после подтверждения дословной команды.
//! В демо (без рабочего профиля) записей в конфиге нет — показываются
//! вымышленные записи `demo_entries` с локальными пробами, кнопки отключены.
//! Серверы Amber из egui здесь не показываются: у GPUI-оболочки нет источника
//! сводки amber-admin, выдумывать её нельзя.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use anvil_core::fleet::{Ask, Entry, Group, Status, What, parse_probe};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Button, ConfirmDialog, Dialog, DialogState, Dot, EmptyState, IconButton, Mono, Note, SectionLabel, Spinner,
    TextInput, Title, Tone, install_key_guard,
};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Subscription, Task, Window, div, px};

use super::ShellView;

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние экрана парка: статусы проверок, запрос подтверждения, форма
/// записи и фоновые задачи. Живёт в `ShellView` полем `forge_fleet`.
#[derive(Default)]
pub(super) struct State {
    /// Статусы по имени записи — результат [`anvil_core::fleet::check`].
    statuses: HashMap<String, Status>,
    /// Идёт проверка всех записей.
    busy: bool,
    /// Задача проверки: ручка держит её живой до завершения.
    check_task: Option<Task<()>>,
    /// Задача команды: ручка держит её живой до завершения.
    cmd_task: Option<Task<()>>,
    /// Итог последней выполненной команды (код и хвост вывода), одной строкой.
    last_result: Option<String>,
    /// Запрос подтверждения: команда ещё не запущена.
    ask: Option<Ask>,
    pub(super) ask_state: DialogState,
    _ask_guard: Option<Subscription>,
    /// Форма новой записи.
    pub(super) form_state: DialogState,
    _form_guard: Option<Subscription>,
    form_group: Group,
    group_focus: Vec<FocusHandle>,
    pub(super) form_fields: HashMap<String, Entity<TextInput>>,
    /// Текущий текст полей формы по ключу поля (приём холдера текста оболочки).
    form_texts: Rc<RefCell<HashMap<String, String>>>,
    /// Ручки фокуса controls экрана по ключу: создаются один раз.
    dyn_focus: HashMap<String, FocusHandle>,
}

impl State {
    fn focus(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Перехватчики клавиш диалогов — лениво, при первом показе экрана:
    /// `Default` состояния контекста оболочки ещё не имеет.
    fn ensure_guards(&mut self, cx: &mut Context<ShellView>) {
        if self._ask_guard.is_none() {
            self._ask_guard = Some(install_key_guard(self.ask_state.clone(), cx));
        }
        if self._form_guard.is_none() {
            self._form_guard = Some(install_key_guard(self.form_state.clone(), cx));
        }
    }

    /// Попросить подтверждение команды записи: `true`, если команда записана.
    fn ask_for(&mut self, entry: &Entry, what: What) -> bool {
        self.ask = Ask::for_entry(entry, what);
        self.ask.is_some()
    }

    /// Отменить запрос: команда не выполняется — только выбрасывается запрос.
    fn cancel_ask(&mut self) {
        if let Some(ask) = self.ask.take() {
            ask.cancel();
        }
    }
}

/// Вымышленные записи демо: пробы только локальные (закрытый порт или не
/// задана), команды — безвредные `echo`; в демо `can_edit()` ложен, поэтому
/// ни проверка по-настоящему, ни команды не запускаются кнопками.
fn demo_entries() -> Vec<Entry> {
    vec![
        Entry {
            name: "demo-server".into(),
            group: Group::Server,
            probe: "tcp:127.0.0.1:1".into(),
            update_cmd: "echo demo-update".into(),
            rollback_cmd: "echo demo-rollback".into(),
        },
        Entry { name: "demo-bot".into(), group: Group::Bot, ..Entry::default() },
        Entry {
            name: "demo-service".into(),
            group: Group::Service,
            probe: "tcp:127.0.0.1:1".into(),
            ..Entry::default()
        },
    ]
}

fn group_label(group: Group) -> &'static str {
    match group {
        Group::Server => t("Серверы"),
        Group::Bot => t("Боты"),
        Group::Service => t("Службы"),
    }
}

fn state_text(state: anvil_core::fleet::State) -> (Tone, &'static str) {
    use anvil_core::fleet::State as FleetState;
    match state {
        FleetState::Up => (Tone::Success, t("жив")),
        FleetState::Down => (Tone::Danger, t("не отвечает")),
        FleetState::Unknown => (Tone::Neutral, t("не проверяется")),
    }
}

impl ShellView {
    /// Записи экрана: конфиг как есть; без рабочего профиля и пустого конфига —
    /// вымышленные демо-записи.
    fn fleet_entries(&self) -> Vec<Entry> {
        if !self.config.fleet.is_empty() {
            self.config.fleet.clone()
        } else if self.demo_mode() && !self.inputs.is_empty() {
            demo_entries()
        } else {
            Vec::new()
        }
    }

    /// Проверить все записи в фоне (`fleet::check` в общем ядре).
    fn fleet_refresh(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.forge_fleet.busy {
            return;
        }
        let entries = self.fleet_entries();
        if entries.is_empty() {
            return;
        }
        self.forge_fleet.busy = true;
        let requested = entries.clone();
        let bg = cx.background_executor().spawn(async move {
            entries.iter().map(|e| (e.name.clone(), anvil_core::fleet::check(e))).collect::<Vec<_>>()
        });
        self.forge_fleet.check_task = Some(cx.spawn(async move |this, cx| {
            let list = bg.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_fleet.busy = false;
                this.forge_fleet.check_task = None;
                if this.can_edit() && requested == this.config.fleet {
                    this.forge_fleet.statuses = list.into_iter().collect();
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// Запустить подтверждённую команду в фоне; итог — строкой под шапкой.
    fn fleet_run_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.forge_fleet.ask.take() else { return };
        if !self.can_edit()
            || self.forge_fleet.cmd_task.is_some()
            || !self.config.fleet.iter().any(|e| Ask::for_entry(e, ask.what).as_ref() == Some(&ask))
        {
            return;
        }
        let name = ask.name.clone();
        let what = ask.what;
        let command = ask.confirm();
        self.push_toast(format!("{name}: {}", t("команда запущена")), Tone::Accent, cx);
        let bg = cx.background_executor().spawn(async move { anvil_core::fleet::run_command(&command) });
        self.forge_fleet.cmd_task = Some(cx.spawn(async move |this, cx| {
            let (code, tail) = bg.await;
            let _ = this.update(cx, |this, cx| {
                this.forge_fleet.cmd_task = None;
                let word = match what {
                    What::Update => t("Обновление"),
                    What::Rollback => t("Откат"),
                };
                let text = if tail.is_empty() {
                    format!("{name}: {word}, {} {code}", t("код"))
                } else {
                    format!("{name}: {word}, {} {code}\n{tail}", t("код"))
                };
                this.forge_fleet.last_result = Some(text);
                cx.notify();
            });
        }));
    }

    /// Убрать запись: только в рабочем профиле и с записью конфига.
    fn fleet_remove(&mut self, name: &str, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let backup = self.config.fleet.clone();
        self.config.fleet.retain(|e| e.name != name);
        if !self.save_settings(cx) {
            self.config.fleet = backup;
            return;
        }
        self.forge_fleet.statuses.remove(name);
        cx.notify();
    }

    /// Открыть форму записи пустой (как «Добавить…» в egui).
    fn fleet_open_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        self.forge_fleet.form_group = Group::Server;
        self.forge_fleet.form_texts.borrow_mut().clear();
        for field in self.forge_fleet.form_fields.values() {
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }
        self.forge_fleet.form_state.open(window, cx);
        cx.notify();
    }

    /// Поле формы по ключу: создаётся один раз при первом показе диалога.
    fn fleet_field(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        key: &'static str,
        label: &'static str,
        placeholder: &'static str,
        mono: bool,
    ) -> Entity<TextInput> {
        let id = format!("shell-fleet-form-{key}");
        if let Some(field) = self.forge_fleet.form_fields.get(&id) {
            return field.clone();
        }
        let focus = self.forge_fleet.focus(cx, &format!("form-{key}"));
        let disabled = !self.can_edit();
        let texts = Rc::clone(&self.forge_fleet.form_texts);
        let owner = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, label, focus)
                .element_id(ElementId::from(id.clone()))
                .placeholder(placeholder)
                .mono(mono)
                .clearable(false)
                .disabled(disabled)
                .on_change(move |value, _window, cx| {
                    texts.borrow_mut().insert(key.to_owned(), value.to_owned());
                    let _ = owner.update(cx, |_, cx| cx.notify());
                })
        });
        self.forge_fleet.form_fields.insert(id, field.clone());
        field
    }

    /// Сохранить запись из формы: проверки те же, что в egui (имя непусто и
    /// свободно, проба разобрана или пуста); запись — только через
    /// `save_settings`, при отказе прежний список возвращается.
    fn fleet_submit_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let texts = self.forge_fleet.form_texts.borrow();
        let text = |key: &str| texts.get(key).cloned().unwrap_or_default();
        let entry = Entry {
            name: text("name").trim().to_owned(),
            group: self.forge_fleet.form_group,
            probe: text("probe").trim().to_owned(),
            update_cmd: text("update").trim().to_owned(),
            rollback_cmd: text("rollback").trim().to_owned(),
        };
        drop(texts);
        let bad_probe = !entry.probe.is_empty() && parse_probe(&entry.probe) == anvil_core::fleet::Probe::None;
        let taken = self.config.fleet.iter().any(|e| e.name == entry.name);
        if entry.name.is_empty() || taken || bad_probe {
            return;
        }
        let backup = self.config.fleet.clone();
        self.config.fleet.push(entry);
        if !self.save_settings(cx) {
            self.config.fleet = backup;
            return;
        }
        self.forge_fleet.form_state.complete(window, cx);
        self.forge_fleet.form_texts.borrow_mut().clear();
        self.fleet_refresh(cx);
        cx.notify();
    }

    /// Экран «Парк серверов» Кузницы (маршрут `ForgeFleet` подключает каркас).
    pub(super) fn forge_fleet(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.forge_fleet.ensure_guards(cx);
        let editable = self.can_edit();
        let entries = self.fleet_entries();

        let mut page = Self::page_base(palette).text_color(super::col(palette.text));
        // Шапка: заголовок, крутилка проверки и действия.
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        header = header.child(Title::decorative(palette, t("Парк серверов")));
        header = header.child(div().flex_1());
        if self.forge_fleet.busy {
            header = header.child(Spinner::new(palette, "shell-fleet-busy", t("Проверить сейчас")).size(14.0));
        }
        let add_focus = self.forge_fleet.focus(cx, "add");
        header = header.child(
            Button::secondary(palette, "shell-fleet-add", t("Добавить…"))
                .disabled(!editable)
                .focus(add_focus)
                .on_click(cx, |this, window, cx| this.fleet_open_form(window, cx)),
        );
        let refresh_focus = self.forge_fleet.focus(cx, "refresh");
        header = header.child(
            Button::secondary(palette, "shell-fleet-refresh", t("Проверить сейчас"))
                .disabled(!editable || self.forge_fleet.busy)
                .focus(refresh_focus)
                .on_click(cx, |this, _window, cx| {
                    if !this.forge_fleet.busy {
                        this.fleet_refresh(cx);
                    }
                }),
        );
        page = page.child(header);
        page = page.child(Note::decorative(
            palette,
            t(
                "Серверы и боты семьи. Anvil проверяет порт или адрес; обновление и откат — командами, которые вы записали сами.",
            ),
        ));
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: запись и команды отключены")));
        }
        if let Some(result) = &self.forge_fleet.last_result {
            page = page.child(Mono::decorative(palette, result.clone()));
        }

        // Группы записей: точка состояния, имя, версия/задержка/давно и
        // справа — обновить/откатить (если команды записаны) и убрать.
        let mut body = div()
            .id(ElementId::from("shell-fleet-scroll"))
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .flex()
            .flex_col();
        if entries.is_empty() {
            body = body.child(
                EmptyState::new(palette, "shell-fleet-empty", t("Записей нет"), Icon::Server, t("Записей нет"))
                    .text(t(
                        "Добавьте сервер или бота: имя, как проверять (tcp:хост:порт или адрес http) и, если нужно, команды обновления и отката.",
                    )),
            );
        }
        for group in [Group::Server, Group::Bot, Group::Service] {
            let group_entries: Vec<(usize, &Entry)> =
                entries.iter().enumerate().filter(|(_, e)| e.group == group).collect();
            if group_entries.is_empty() {
                continue;
            }
            body = body.child(SectionLabel::decorative(palette, group_label(group)));
            for (index, entry) in group_entries {
                let status = self.forge_fleet.statuses.get(&entry.name).cloned();
                let status = status.as_ref();
                let (tone, text) =
                    status.map_or((Tone::Neutral, t("ещё не проверяли")), |s| state_text(s.state));
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row.child(Dot::decorative(palette, tone));
                row = row.child(div().child(entry.name.clone()));
                row = row.child(Note::decorative(palette, text));
                if let Some(status) = status {
                    if let Some(version) = &status.version {
                        row = row.child(Mono::decorative(palette, version.clone()).color(palette.weak));
                    }
                    if let Some(ms) = status.latency_ms {
                        row = row.child(Note::decorative(palette, format!("{ms} {}", t("мс"))));
                    }
                    row = row.child(Note::decorative(palette, anvil_core::i18n::ago(status.checked)));
                }
                row = row.child(div().flex_1());
                // Обновить / откатить — только если команда записана; запуск
                // идёт через подтверждение ниже, здесь лишь запрос.
                for (what, label, kind_at) in [
                    (What::Update, t("Обновить"), "shell-fleet-update"),
                    (What::Rollback, t("Откатить"), "shell-fleet-rollback"),
                ] {
                    if entry.command(what).is_none() {
                        continue;
                    }
                    let entry_for_ask = entry.clone();
                    let focus = self.forge_fleet.focus(cx, &format!("{}-{index}", kind_at));
                    let button = match what {
                        What::Update => Button::secondary_at(palette, ElementId::named_usize(kind_at, index), label),
                        What::Rollback => Button::ghost_at(palette, ElementId::named_usize(kind_at, index), label),
                    };
                    row = row.child(
                        button.disabled(!editable || self.forge_fleet.cmd_task.is_some()).focus(focus).on_click(
                            cx,
                            move |this, window, cx| {
                                if this.can_edit() && this.forge_fleet.ask_for(&entry_for_ask, what) {
                                    this.forge_fleet.ask_state.open(window, cx);
                                    cx.notify();
                                }
                            },
                        ),
                    );
                }
                let remove_name = entry.name.clone();
                let remove_focus = self.forge_fleet.focus(cx, &format!("remove-{index}"));
                row = row.child(
                    IconButton::at(
                        palette,
                        ElementId::named_usize("shell-fleet-remove", index),
                        Icon::Trash,
                        t("Убрать запись"),
                    )
                    .tooltip(t("Убрать запись"))
                    .disabled(!editable)
                    .focus(remove_focus)
                    .on_click(cx, move |this, _window, cx| this.fleet_remove(&remove_name, cx)),
                );
                body = body.child(row);
                if let Some(error) = status.and_then(|s| s.error.as_ref()) {
                    body = body
                        .child(div().pl(px(18.0)).child(Mono::decorative(palette, error.clone()).color(palette.weak)));
                }
                body = body.child(div().h(px(4.0)));
            }
            body = body.child(div().h(px(12.0)));
        }
        page.child(body)
    }

    pub(super) fn fleet_overlay(&mut self, mut page: Div, palette: Palette, cx: &mut Context<Self>) -> Div {
        let lang = self.lang();
        let editable = self.can_edit();

        // Форма записи: поля те же, что в egui; «Добавить» активна только при
        // валидных данных (имя свободно, проба разобрана или пуста).
        if self.forge_fleet.form_state.is_open() {
            if self.forge_fleet.group_focus.is_empty() {
                self.forge_fleet.group_focus = (0..3).map(|_| tab_stop_handle(cx)).collect();
            }
            let group_focus = self.forge_fleet.group_focus.clone();
            let name_field = self.fleet_field(palette, cx, "name", t("Имя"), t("Имя"), false);
            let probe_field = self.fleet_field(
                palette,
                cx,
                "probe",
                t("Как проверять"),
                "tcp:host:port  /  https://host/health",
                true,
            );
            let update_field = self.fleet_field(
                palette,
                cx,
                "update",
                t("Команда обновления (по желанию)"),
                t("Команда обновления (по желанию)"),
                true,
            );
            let rollback_field = self.fleet_field(
                palette,
                cx,
                "rollback",
                t("Команда отката (по желанию)"),
                t("Команда отката (по желанию)"),
                true,
            );
            let texts = self.forge_fleet.form_texts.borrow();
            let name_text = texts.get("name").cloned().unwrap_or_default();
            let probe_text = texts.get("probe").cloned().unwrap_or_default();
            drop(texts);
            let bad_probe = !probe_text.trim().is_empty() && parse_probe(&probe_text) == anvil_core::fleet::Probe::None;
            let taken = self.config.fleet.iter().any(|e| e.name == name_text.trim());
            let valid = editable && !name_text.trim().is_empty() && !taken && !bad_probe;

            let mut form = div().flex().flex_col().gap(px(sizes::GAP_Y));
            form = form.child(SectionLabel::decorative(palette, t("Имя")));
            form = form.child(name_field);
            form = form.child(
                Segmented::new(
                    palette,
                    "shell-fleet-form-group",
                    t("Группа"),
                    vec![
                        SegmentedOption::new(Group::Server, t("Сервер")),
                        SegmentedOption::new(Group::Bot, t("Бот")),
                        SegmentedOption::new(Group::Service, t("Служба")),
                    ],
                    self.forge_fleet.form_group,
                )
                .focus_handles(group_focus.clone())
                .on_change(cx, |this, group, _window, cx| {
                    this.forge_fleet.form_group = group;
                    cx.notify();
                }),
            );
            form = form.child(SectionLabel::decorative(palette, t("Как проверять")));
            form = form.child(probe_field);
            if bad_probe {
                form =
                    form.child(Note::decorative(palette, t("Нужно tcp:хост:порт или адрес на http:// или https://.")));
            }
            form = form.child(SectionLabel::decorative(palette, t("Команда обновления (по желанию)")));
            form = form.child(update_field);
            form = form.child(SectionLabel::decorative(palette, t("Команда отката (по желанию)")));
            form = form.child(rollback_field);
            if taken {
                form = form.child(Note::decorative(palette, t("Запись с таким именем уже есть.")));
            }
            let submit_focus = self.forge_fleet.focus(cx, "form-submit");
            form = form.child(
                Button::primary(palette, "shell-fleet-form-add", t("Добавить"))
                    .disabled(!valid)
                    .focus(submit_focus.clone())
                    .on_click(cx, |this, window, cx| this.fleet_submit_form(window, cx)),
            );
            let close_focus = self.forge_fleet.focus(cx, "form-close");
            let cycle: Vec<FocusHandle> = ["form-name", "form-probe", "form-update", "form-rollback"]
                .into_iter()
                .map(|key| self.forge_fleet.focus(cx, key))
                .chain(group_focus.iter().cloned())
                .chain([submit_focus])
                .collect();
            let initial_focus = self.forge_fleet.focus(cx, "form-name");
            page = page.child(
                Dialog::new(palette, lang, "shell-fleet-form", t("Запись парка"), 520.0)
                    .state(self.forge_fleet.form_state.clone())
                    .focus_close(close_focus)
                    .focus_cycle(cycle)
                    .initial_focus(initial_focus)
                    .child(form)
                    .on_close(cx, |this, _window, cx| {
                        this.forge_fleet.form_texts.borrow_mut().clear();
                        cx.notify();
                    }),
            );
        }

        // Подтверждение команды: команда дословно; отмена не запускает ничего.
        if self.forge_fleet.ask_state.is_open()
            && let Some(ask) = self.forge_fleet.ask.clone()
        {
            let heading = match ask.what {
                What::Update => format!("{} {}?", t("Обновить"), ask.name),
                What::Rollback => format!("{} {}?", t("Откатить"), ask.name),
            };
            let label = match ask.what {
                What::Update => t("Обновить"),
                What::Rollback => t("Откатить"),
            };
            let lines = [t("Будет выполнено на этом ПК:").to_owned(), ask.command.clone()];
            let focus_close = self.forge_fleet.focus(cx, "ask-close");
            let focus_cancel = self.forge_fleet.focus(cx, "ask-cancel");
            let focus_confirm = self.forge_fleet.focus(cx, "ask-confirm");
            page = page.child(
                ConfirmDialog::at(
                    palette,
                    lang,
                    ElementId::from("shell-fleet-ask"),
                    heading,
                    label,
                    ask.what == What::Rollback,
                )
                .state(self.forge_fleet.ask_state.clone())
                .lines(lines)
                .focus_close(focus_close)
                .focus_cancel(focus_cancel)
                .focus_confirm(focus_confirm)
                .on_confirm(cx, |this, _window, cx| {
                    this.fleet_run_confirmed(cx);
                })
                .on_cancel(cx, |this, _window, cx| {
                    this.forge_fleet.cancel_ask();
                    cx.notify();
                })
                .on_close(cx, |this, _window, cx| {
                    this.forge_fleet.cancel_ask();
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
    fn cancel_ask_runs_no_command() {
        // Отмена без команды: запрос поднят, но после отмены запускать нечего —
        // ни итога, ни фоновой задачи, ни разобранной команды у подтверждённого пути.
        let entry = Entry { name: "demo".into(), update_cmd: "echo should-not-run".into(), ..Entry::default() };
        let mut state = State::default();
        assert!(state.ask_for(&entry, What::Update));
        state.cancel_ask();
        assert!(state.ask.is_none());
        assert!(state.last_result.is_none());
        assert!(state.cmd_task.is_none());
        // Пустая команда подтверждения не просит вовсе.
        assert!(!state.ask_for(&Entry::default(), What::Update));
        assert!(state.ask.is_none());
    }
}
