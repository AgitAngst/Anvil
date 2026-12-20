//! Вкладка «Обслуживание» вида «Серверы» GPUI (этап 8, `migrate-anvil-desktop`):
//! экран egui `maintenance` в `ui/servers.rs` поверх общего ядра
//! `anvil_core::servers`. Выбор модуля владелец делает снаружи (каркас), здесь
//! берётся уже выбранный (`server_module`). Набор команд полный: обновление
//! (через `server_install_begin` — форму ставит соседний модуль установки),
//! резервная копия, запуск/остановка/перезапуск службы, действия манифеста
//! и удаление сервера. Всё, что выходит за контракт ядра, Anvil показывает
//! дословно и подтверждает; удаление — всегда с вводом имени сервера.
//! Рабочие операции — только при `can_edit()` и только через
//! `server_start` — единственный путь запуска ядра с проверками.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

use anvil_core::machine::{Machine, Seen};
use anvil_core::servers::{Job, Verb};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Button, Card, CardTitle, ConfirmDialog, Dialog, DialogState, EmptyState, Mono, Note, TextInput, install_key_guard,
};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Subscription, Window, div, px};

use super::ShellView;

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// «Имя» в кавычках языка окна (как в egui `q`).
fn quoted(name: &str) -> String {
    if anvil_core::i18n::is_english() { format!("\"{name}\"") } else { format!("«{name}»") }
}

/// Подтверждаемое действие манифеста: что именно владелец согласился выполнить.
/// Команда дословна — та, что покажется в окне; при подтверждении она
/// пересобирается и сверяется, чтобы в запуск не ушла другая строка.
#[derive(Clone)]
struct PendingAction {
    machine_id: String,
    module: String,
    instance: Option<String>,
    index: usize,
    label: String,
    command: String,
}

/// Подтверждаемое удаление: имя — то, что владелец должен набрать дословно
/// (имя экземпляра, а без экземпляра — имя модуля из манифеста).
#[derive(Clone)]
struct PendingUninstall {
    machine_id: String,
    module: String,
    instance: Option<String>,
    name: String,
    command: String,
    data_dir: String,
}

/// Состояние вкладки обслуживания: два подтверждения (действие манифеста и
/// удаление с вводом имени), поле ввода имени и ручки фокуса по ключам.
/// Живёт в `ShellView` полем `server_actions`.
#[derive(Default)]
pub(super) struct State {
    /// Запрос подтверждения действия манифеста; нет — запускать нечего.
    ask: Option<PendingAction>,
    pub(super) ask_state: DialogState,
    _ask_guard: Option<Subscription>,
    /// Запрос удаления сервера: команда ещё не выполнена.
    uninstall: Option<PendingUninstall>,
    pub(super) uninstall_state: DialogState,
    _uninstall_guard: Option<Subscription>,
    /// Поле ввода имени при удалении: создаётся один раз при первом показе.
    uninstall_field: Option<Entity<TextInput>>,
    /// Текущий текст поля ввода имени (приём холдера текста оболочки):
    /// `on_change` поля пишет сюда, экран будит вид, чтобы кнопка ожила.
    uninstall_text: Rc<RefCell<String>>,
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
        if self._uninstall_guard.is_none() {
            self._uninstall_guard = Some(install_key_guard(self.uninstall_state.clone(), cx));
        }
    }

    /// Отменить действие: запрос выбрасывается, команда не выполняется.
    fn cancel_ask(&mut self) {
        self.ask = None;
    }

    /// Отменить удаление: запрос и набранное имя выбрасываются.
    fn cancel_uninstall(&mut self) {
        self.uninstall = None;
        self.uninstall_text.borrow_mut().clear();
    }
}

/// Действие манифеста по индексу: подпись, дословная команда и флаг подтверждения.
/// `None` — действия нет или команда не собралась (манифест битый по месту):
/// запускать нечего и в подтверждение показывать нечего.
fn action_for(
    manifest: &anvil_servers::Manifest,
    instance: Option<&str>,
    index: usize,
) -> Option<(String, String, bool)> {
    let action = manifest.actions.get(index)?;
    let command = manifest.action_command(index, &ctx(instance)).ok()?;
    Some((action.label.clone(), command, action.confirm))
}

/// Удаление по манифесту и выбранному серверу: имя для ввода, дословная команда
/// и каталог данных для предупреждения. `None` — команды `uninstall` нет.
fn uninstall_for(manifest: &anvil_servers::Manifest, seen: &Seen) -> Option<(String, String, String)> {
    let command = manifest
        .command(anvil_servers::CommandKind::Uninstall, &BTreeMap::new(), &ctx(seen.instance.as_deref()))
        .ok()?;
    let name = seen.instance.clone().unwrap_or_else(|| manifest.name.clone());
    let data_dir = manifest.naming(seen.instance.as_deref()).map_or_else(|_| manifest.data_dir.clone(), |n| n.data_dir);
    Some((name, command, data_dir))
}

/// Контекст подстановки команд манифеста для действий и удаления (без `{dir}`).
fn ctx(instance: Option<&str>) -> anvil_servers::Context<'_> {
    anvil_servers::Context { instance, dir: None }
}

/// Совпало ли набранное с именем, которое надо ввести для удаления:
/// с краёв обрезается, регистр и буквы — дословно.
fn uninstall_matches(typed: &str, expected: &str) -> bool {
    typed.trim() == expected
}

impl ShellView {
    /// Поле ввода имени при удалении: создаётся один раз, текст уходит в
    /// общий холдер состояния, вид будит `on_change` (как поля Кузницы).
    fn server_actions_uninstall_field(&mut self, palette: Palette, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = &self.server_actions.uninstall_field {
            return field.clone();
        }
        let focus = self.server_actions.focus(cx, "uninstall-input");
        let texts = Rc::clone(&self.server_actions.uninstall_text);
        let owner = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, t("Имя"), focus)
                .element_id(ElementId::from("shell-server-actions-uninstall-input"))
                .placeholder(t("Имя"))
                .clearable(false)
                .on_change(move |value, _window, cx| {
                    *texts.borrow_mut() = value.to_owned();
                    let _ = owner.update(cx, |_, cx| cx.notify());
                })
        });
        self.server_actions.uninstall_field = Some(field.clone());
        field
    }

    /// Нажать кнопку действия манифеста: с подтверждением — открыть диалог
    /// с дословной командой; без — запустить сразу (`confirm = false` в манифесте).
    fn server_actions_begin_action(
        &mut self,
        machine: &Machine,
        seen: &Seen,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit() {
            return;
        }
        let Some(manifest) = self.server_manifest(&seen.module) else { return };
        let Some((label, command, confirm)) = action_for(&manifest, seen.instance.as_deref(), index) else {
            return;
        };
        if confirm {
            self.server_actions.ask = Some(PendingAction {
                machine_id: machine.id.clone(),
                module: seen.module.clone(),
                instance: seen.instance.clone(),
                index,
                label,
                command,
            });
            self.server_actions.ask_state.open(window, cx);
            cx.notify();
        } else {
            self.server_start(
                &machine.id,
                Job::Action { module: seen.module.clone(), instance: seen.instance.clone(), index },
                cx,
            );
        }
    }

    /// Подтверждённое действие: машина и манифест перечитываются, команда
    /// пересобирается и сверяется с показанной — только тогда запуск.
    fn server_actions_confirm_action(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.server_actions.ask.take() else { return };
        if !self.can_edit() {
            return;
        }
        let Some(machine) = self.config.servers.iter().find(|m| m.id == pending.machine_id).cloned() else {
            return;
        };
        let Some(manifest) = self.server_manifest(&pending.module) else { return };
        let current = action_for(&manifest, pending.instance.as_deref(), pending.index);
        if current.as_ref().map(|(_, command, _)| command) != Some(&pending.command) {
            return;
        }
        self.server_start(
            &machine.id,
            Job::Action { module: pending.module, instance: pending.instance, index: pending.index },
            cx,
        );
    }

    /// Открыть удаление выбранного сервера: дословная команда, каталог данных
    /// и пустое поле ввода имени — удаление только после его совпадения.
    fn server_actions_begin_uninstall(
        &mut self,
        machine: &Machine,
        seen: &Seen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit() {
            return;
        }
        let Some(manifest) = self.server_manifest(&seen.module) else { return };
        let Some((name, command, data_dir)) = uninstall_for(&manifest, seen) else { return };
        self.server_actions.uninstall = Some(PendingUninstall {
            machine_id: machine.id.clone(),
            module: seen.module.clone(),
            instance: seen.instance.clone(),
            name,
            command,
            data_dir,
        });
        self.server_actions.uninstall_text.borrow_mut().clear();
        if let Some(field) = &self.server_actions.uninstall_field {
            field.update(cx, |field, cx| field.set_value("", window, cx));
        }
        self.server_actions.uninstall_state.open(window, cx);
        cx.notify();
    }

    /// Подтверждённое удаление: набранное имя совпало дословно, машина и
    /// манифест перечитаны, команда та же, что показывали, — тогда запуск
    /// и закрытие диалога. Иначе — ничего (диалог можно закрыть отменой).
    fn server_actions_confirm_uninstall(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.server_actions.uninstall.clone() else { return };
        if !self.can_edit() {
            return;
        }
        let typed = self.server_actions.uninstall_text.borrow().clone();
        if !uninstall_matches(&typed, &pending.name) {
            return;
        }
        let Some(machine) = self.config.servers.iter().find(|m| m.id == pending.machine_id).cloned() else {
            return;
        };
        let Some(manifest) = self.server_manifest(&pending.module) else { return };
        let seen = Seen { module: pending.module.clone(), instance: pending.instance.clone(), ..Seen::default() };
        let current = uninstall_for(&manifest, &seen);
        if current.as_ref().map(|(_, command, _)| command) != Some(&pending.command) {
            return;
        }
        self.server_actions.uninstall_state.complete(window, cx);
        self.server_actions.cancel_uninstall();
        self.server_start(&machine.id, Job::Uninstall { module: pending.module, instance: pending.instance }, cx);
    }

    /// Вкладка «Обслуживание» выбранной машины и выбранного извне модуля:
    /// обновление и копия, служба, действия манифеста, удаление.
    pub(super) fn server_actions(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.server_actions.ensure_guards(cx);
        let editable = self.can_edit();
        let mut page = div().flex().flex_col().gap(px(sizes::GAP_Y)).text_color(super::col(palette.text));
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: запись и команды отключены")));
        }
        let Some(machine) = self.server_machine() else {
            return page.child(
                EmptyState::new(
                    palette,
                    "shell-server-actions-no-machine",
                    t("Машина не выбрана"),
                    Icon::Server,
                    t("Машина не выбрана"),
                )
                .text(
                    t("Добавьте машину кнопкой «+» слева: Anvil подключится по SSH и покажет, какие серверы на ней стоят."),
                ),
            );
        };
        let busy = self.servers.busy(&machine.id);
        let enabled = editable && !busy;
        let Some(seen) = self.server_module() else {
            return page.child(
                EmptyState::new(
                    palette,
                    "shell-server-actions-empty",
                    t("Серверов нет"),
                    Icon::Server,
                    t("Серверов нет"),
                )
                .text(t("Сначала поставьте сервер или проверьте машину.")),
            );
        };
        let Some(manifest) = self.server_manifest(&seen.module) else {
            return page.child(Note::decorative(
                palette,
                t("Манифеста этого сервера нет в папке modules: обслуживать его из Anvil нельзя."),
            ));
        };
        let machine_for_click = machine.clone();
        let seen_for_click = seen.clone();

        // Обновление и копия: обновление открывает форму установки (её ведёт
        // соседний модуль), копия идёт командой манифеста сразу, без окна.
        let has_backup = manifest.commands.backup.is_some();
        let mut update_row = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
        let update_focus = self.server_actions.focus(cx, "update");
        let machine_update = machine.clone();
        let seen_update = seen.clone();
        update_row = update_row.child(
            Button::secondary(palette, "shell-server-actions-update", t("Обновить…"))
                .disabled(!enabled)
                .focus(update_focus)
                .on_click(cx, move |this, window, cx| {
                    if this.can_edit() {
                        this.server_install_begin(machine_update.clone(), Some(seen_update.clone()), window, cx);
                    }
                }),
        );
        let backup_focus = self.server_actions.focus(cx, "backup");
        let machine_backup = machine.clone();
        let seen_backup = seen.clone();
        update_row = update_row.child(
            Button::secondary(palette, "shell-server-actions-backup", t("Сделать копию"))
                .disabled(!enabled || !has_backup)
                .focus(backup_focus)
                .on_click(cx, move |this, _window, cx| {
                    if this.can_edit() {
                        this.server_start(
                            &machine_backup.id,
                            Job::Backup { module: seen_backup.module.clone(), instance: seen_backup.instance.clone() },
                            cx,
                        );
                    }
                }),
        );
        let mut update_card = div().flex().flex_col().gap(px(sizes::GAP_Y));
        update_card = update_card.child(update_row);
        if !has_backup {
            update_card = update_card.child(Note::decorative(palette, t("В манифесте нет команды backup.")));
        }
        update_card = update_card.child(Note::decorative(
            palette,
            t("Обновление ставит последний выпуск поверх: файл проверяется по SHA256SUMS. Копия ложится на самой машине, в /var/backups/anvil."),
        ));
        page = page.child(
            Card::new(palette, "shell-server-actions-update-card", t("Обновление и копия"))
                .child(CardTitle::decorative(palette, Icon::Download, t("Обновление и копия")))
                .child(div().h(px(sizes::GAP_Y)))
                .child(update_card),
        );

        // Служба: запуск, остановка, перезапуск и журнал — команды ядра,
        // идут без окна подтверждения (команда видна в «Ходе работы»).
        let service_name = manifest.naming(seen.instance.as_deref()).map(|n| n.service).unwrap_or_default();
        let mut service_row = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
        for (verb, label, id) in [
            (Verb::Start, t("Запустить"), "shell-server-actions-start"),
            (Verb::Restart, t("Перезапустить"), "shell-server-actions-restart"),
            (Verb::Stop, t("Остановить"), "shell-server-actions-stop"),
        ] {
            let focus = self.server_actions.focus(cx, id);
            let machine_verb = machine.clone();
            let seen_verb = seen.clone();
            service_row =
                service_row.child(Button::secondary(palette, id, label).disabled(!enabled).focus(focus).on_click(
                    cx,
                    move |this, _window, cx| {
                        if this.can_edit() {
                            this.server_start(
                                &machine_verb.id,
                                Job::Service {
                                    module: seen_verb.module.clone(),
                                    instance: seen_verb.instance.clone(),
                                    verb,
                                },
                                cx,
                            );
                        }
                    },
                ));
        }
        let journal_focus = self.server_actions.focus(cx, "journal");
        let machine_journal = machine.clone();
        let seen_journal = seen.clone();
        service_row = service_row.child(
            Button::ghost(palette, "shell-server-actions-journal", t("Журнал"))
                .disabled(!enabled)
                .focus(journal_focus)
                .on_click(cx, move |this, _window, cx| {
                    if this.can_edit() {
                        this.server_tab = 2;
                        this.server_start(
                            &machine_journal.id,
                            Job::Journal {
                                module: seen_journal.module.clone(),
                                instance: seen_journal.instance.clone(),
                            },
                            cx,
                        );
                    }
                }),
        );
        let mut service_card = div().flex().flex_col().gap(px(sizes::GAP_Y));
        service_card = service_card.child(service_row);
        if !service_name.is_empty() {
            service_card = service_card
                .child(Mono::decorative(palette, format!("systemctl · {service_name}")).color(palette.weak));
        }
        page = page.child(
            Card::new(palette, "shell-server-actions-service-card", t("Служба"))
                .child(CardTitle::decorative(palette, Icon::Play, t("Служба")))
                .child(div().h(px(sizes::GAP_Y)))
                .child(service_card),
        );

        // Действия манифеста: подпись и дословная команда рядом; подтверждение
        // — по флагу манифеста (по умолчанию да, многоточие в подписи).
        if !manifest.actions.is_empty() {
            let mut actions_body = div().flex().flex_col().gap(px(sizes::GAP_Y));
            for (index, action) in manifest.actions.iter().enumerate() {
                let command = manifest.action_command(index, &ctx(seen.instance.as_deref())).unwrap_or_default();
                let label = if action.confirm { format!("{}…", action.label) } else { action.label.clone() };
                let focus = self.server_actions.focus(cx, &format!("action-{index}"));
                let machine_action = machine_for_click.clone();
                let seen_action = seen_for_click.clone();
                let row = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        Button::secondary_at(
                            palette,
                            ElementId::named_usize("shell-server-actions-action", index),
                            label,
                        )
                        .disabled(!enabled)
                        .focus(focus)
                        .on_click(cx, move |this, window, cx| {
                            this.server_actions_begin_action(&machine_action, &seen_action, index, window, cx);
                        }),
                    )
                    .child(Mono::decorative(palette, command).color(palette.weak));
                actions_body = actions_body.child(row);
            }
            page = page.child(
                Card::new(palette, "shell-server-actions-actions-card", t("Действия"))
                    .child(CardTitle::decorative(palette, Icon::Terminal, t("Действия")))
                    .child(div().h(px(sizes::GAP_Y)))
                    .child(actions_body),
            );
        }

        // Удаление: всегда с вводом имени в диалоге ниже; без команды
        // `uninstall` в манифесте кнопка недоступна и причина видна рядом.
        let has_uninstall = manifest.commands.uninstall.is_some();
        let uninstall_focus = self.server_actions.focus(cx, "uninstall-open");
        let machine_uninstall = machine.clone();
        let seen_uninstall = seen.clone();
        let mut delete_card = div().flex().flex_col().gap(px(sizes::GAP_Y));
        delete_card = delete_card.child(Note::decorative(
            palette,
            t("Выполнит команду uninstall этого сервера. Вернуть удалённое нельзя; команду вы увидите дословно."),
        ));
        delete_card = delete_card.child(
            Button::danger(palette, "shell-server-actions-uninstall", t("Удалить сервер…"))
                .disabled(!enabled || !has_uninstall)
                .focus(uninstall_focus)
                .on_click(cx, move |this, window, cx| {
                    this.server_actions_begin_uninstall(&machine_uninstall, &seen_uninstall, window, cx);
                }),
        );
        if !has_uninstall {
            delete_card = delete_card.child(Note::decorative(palette, t("В манифесте нет команды uninstall.")));
        }
        if busy {
            delete_card = delete_card.child(Note::decorative(palette, t("Подождите: на машине идёт работа.")));
        }
        page = page.child(
            Card::new(palette, "shell-server-actions-delete-card", t("Удаление"))
                .child(CardTitle::decorative(palette, Icon::Trash, t("Удаление")))
                .child(div().h(px(sizes::GAP_Y)))
                .child(delete_card),
        );

        page
    }

    /// Открыт ли хоть один диалог обслуживания (каркас вешает оверлей по нему).
    pub(super) fn server_actions_open(&self) -> bool {
        self.server_actions.ask_state.is_open() || self.server_actions.uninstall_state.is_open()
    }

    /// Диалоги обслуживания поверх корня: подтверждение действия манифеста
    /// (дословная команда) и удаление с вводом имени. Оба — реальные диалоги
    /// набора с guard, фокусом-ловушкой и отменой по Esc.
    pub(super) fn server_actions_overlay(
        &mut self,
        mut root: Div,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = self.lang();
        let editable = self.can_edit();

        // Подтверждение действия: команда дословно; отмена не запускает ничего.
        if self.server_actions.ask_state.is_open()
            && let Some(pending) = self.server_actions.ask.clone()
        {
            let machine_name = self
                .config
                .servers
                .iter()
                .find(|m| m.id == pending.machine_id)
                .map_or_else(|| pending.machine_id.clone(), |m| m.name.clone());
            let heading = format!("{} {}?", pending.label, quoted(&machine_name));
            let lines = [
                format!("{} {} {}", t("Будет выполнено на машине"), quoted(&machine_name), t("от root, дословно так:")),
                pending.command.clone(),
            ];
            let focus_close = self.server_actions.focus(cx, "ask-close");
            let focus_cancel = self.server_actions.focus(cx, "ask-cancel");
            let focus_confirm = self.server_actions.focus(cx, "ask-confirm");
            root = root.child(
                ConfirmDialog::at(
                    palette,
                    lang,
                    ElementId::from("shell-server-actions-ask"),
                    heading,
                    t("Выполнить"),
                    false,
                )
                .state(self.server_actions.ask_state.clone())
                .lines(lines)
                .focus_close(focus_close)
                .focus_cancel(focus_cancel)
                .focus_confirm(focus_confirm)
                .on_confirm(cx, |this, _window, cx| {
                    this.server_actions_confirm_action(cx);
                })
                .on_cancel(cx, |this, _window, cx| {
                    this.server_actions.cancel_ask();
                    cx.notify();
                })
                .on_close(cx, |this, _window, cx| {
                    this.server_actions.cancel_ask();
                    cx.notify();
                }),
            );
        }

        // Удаление: дословная команда, предупреждение с каталогом данных и
        // ввод имени; кнопка активна только при дословном совпадении.
        if self.server_actions.uninstall_state.is_open()
            && let Some(pending) = self.server_actions.uninstall.clone()
        {
            let machine_name = self
                .config
                .servers
                .iter()
                .find(|m| m.id == pending.machine_id)
                .map_or_else(|| pending.machine_id.clone(), |m| m.name.clone());
            let field = self.server_actions_uninstall_field(palette, cx);
            let typed = self.server_actions.uninstall_text.borrow().clone();
            let matches = uninstall_matches(&typed, &pending.name);
            let busy = self.servers.busy(&pending.machine_id);
            let can_delete = editable && matches && !busy;

            let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
            body = body.child(Note::decorative(
                palette,
                format!("{} {} {}", t("Будет выполнено на машине"), quoted(&machine_name), t("от root, дословно так:")),
            ));
            body = body.child(Mono::decorative(palette, pending.command.clone()));
            body = body.child(Note::decorative(
                palette,
                format!(
                    "{} {} {}",
                    t("Служба, пользователь и данные сервера, в том числе"),
                    pending.data_dir,
                    t("могут быть удалены. Вернуть их нельзя.")
                ),
            ));
            body = body.child(Note::decorative(
                palette,
                format!("{} {}:", t("Чтобы подтвердить, введите"), quoted(&pending.name)),
            ));
            body = body.child(field);
            if !matches {
                body = body.child(Note::decorative(palette, t("Введите имя сервера, чтобы разрешить удаление.")));
            }
            if busy {
                body = body.child(Note::decorative(palette, t("Подождите: на машине идёт работа.")));
            }
            let delete_focus = self.server_actions.focus(cx, "uninstall-delete");
            let cancel_focus = self.server_actions.focus(cx, "uninstall-cancel");
            let close_focus = self.server_actions.focus(cx, "uninstall-close");
            let input_focus = self.server_actions.focus(cx, "uninstall-input");
            let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
            row = row.child(
                Button::danger(palette, "shell-server-actions-uninstall-go", t("Удалить сервер"))
                    .disabled(!can_delete)
                    .focus(delete_focus.clone())
                    .on_click(cx, |this, window, cx| {
                        this.server_actions_confirm_uninstall(window, cx);
                    }),
            );
            row = row.child(
                Button::ghost(palette, "shell-server-actions-uninstall-cancel", t("Отмена"))
                    .focus(cancel_focus.clone())
                    .on_click(cx, |this, window, cx| {
                        this.server_actions.uninstall_state.complete(window, cx);
                        this.server_actions.cancel_uninstall();
                        cx.notify();
                    }),
            );
            body = body.child(row);
            let title = format!("{} {}?", t("Удалить"), quoted(&pending.name));
            root = root.child(
                Dialog::at(palette, lang, ElementId::from("shell-server-actions-uninstall"), title, 520.0)
                    .state(self.server_actions.uninstall_state.clone())
                    .focus_close(close_focus)
                    .focus_cycle([input_focus.clone(), delete_focus, cancel_focus])
                    .initial_focus(input_focus)
                    .child(body)
                    .on_close(cx, |this, _window, cx| {
                        this.server_actions.cancel_uninstall();
                        cx.notify();
                    }),
            );
        }

        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Учебный манифест на подменах: без uninstall-варианта и с действием.
    const MANIFEST: &str = r#"
id = "relay"
name = "Relay"
service = "relay"
binary = "/opt/relay/relay-server"

[source]
repo = "octo/relay"
assets = { x86_64 = "relay-server" }

[commands]
install = "{bin} install {args}"
status = "{bin} status --json"
backup = "{bin} backup --to {dir}"

[[action]]
label = "Restart gently"
cmd = "systemctl restart {service}"
"#;

    const UNINSTALL_MANIFEST: &str = r#"
id = "relay"
name = "Relay"
instances = true
service = "relay"
binary = "/opt/relay/relay-server"

[source]
repo = "octo/relay"
assets = { x86_64 = "relay-server" }

[commands]
install = "{bin} install {args}"
status = "{bin} status --json"
uninstall = "{bin} uninstall"
"#;

    fn seen(instance: Option<&str>) -> Seen {
        Seen { module: "relay".into(), instance: instance.map(str::to_owned), ..Seen::default() }
    }

    #[test]
    fn manifest_action_is_verbatim_and_confirmed_by_default() {
        let manifest = anvil_servers::Manifest::parse(MANIFEST).unwrap();
        let (label, command, confirm) = action_for(&manifest, None, 0).unwrap();
        assert_eq!(label, "Restart gently");
        assert_eq!(command, "systemctl restart relay");
        assert!(confirm);
        // Индекса нет — действия нет: запускать и подтверждать нечего.
        assert!(action_for(&manifest, None, 7).is_none());
    }

    #[test]
    fn uninstall_needs_the_command_and_the_exact_name() {
        // Без uninstall в манифесте удаления нет вовсе.
        let no_uninstall = anvil_servers::Manifest::parse(MANIFEST).unwrap();
        assert!(uninstall_for(&no_uninstall, &seen(None)).is_none());

        let manifest = anvil_servers::Manifest::parse(UNINSTALL_MANIFEST).unwrap();
        // Основной сервер: имя для ввода — имя модуля, каталог — из манифеста.
        let (name, command, dir) = uninstall_for(&manifest, &seen(None)).unwrap();
        assert_eq!(name, "Relay");
        assert_eq!(command, "/opt/relay/relay-server uninstall");
        assert_eq!(dir, "/var/lib/relay");
        // Экземпляр: имя для ввода — экземпляр, служба и каталог — его собственные.
        let (name, _, dir) = uninstall_for(&manifest, &seen(Some("family"))).unwrap();
        assert_eq!(name, "family");
        assert_eq!(dir, "/var/lib/relay-family");
    }

    #[test]
    fn typed_name_must_match_exactly_after_trim() {
        assert!(uninstall_matches("family", "family"));
        assert!(uninstall_matches("  family  ", "family"));
        assert!(!uninstall_matches("Family", "family"));
        assert!(!uninstall_matches("famil", "family"));
        assert!(!uninstall_matches("", "family"));
    }

    #[test]
    fn cancel_drops_both_requests_and_the_typed_name() {
        let mut state = State {
            ask: Some(PendingAction {
                machine_id: "m1".into(),
                module: "relay".into(),
                instance: None,
                index: 0,
                label: "Restart gently".into(),
                command: "systemctl restart relay".into(),
            }),
            uninstall: Some(PendingUninstall {
                machine_id: "m1".into(),
                module: "relay".into(),
                instance: None,
                name: "Relay".into(),
                command: "/opt/relay/relay-server uninstall".into(),
                data_dir: "/var/lib/relay".into(),
            }),
            uninstall_text: Rc::new(RefCell::new("Relay".to_owned())),
            ..State::default()
        };
        state.cancel_ask();
        state.cancel_uninstall();
        assert!(state.ask.is_none());
        assert!(state.uninstall.is_none());
        // После отмены набранное имя сброшено: совпадение невозможно.
        assert!(state.uninstall_text.borrow().is_empty());
    }
}
