//! «Серверы»: вкладки «Журнал» и «Консоль» GPUI и панель «Ход работы»
//! (задача 8.2 OpenSpec `migrate-anvil-desktop`), экраны egui `ui/servers.rs`
//! (`journal` / `console` / `work_log` / подтверждение `Ask::Console`).
//! Оркестратор даёт выбранную машину и модуль, список машин, шапку и вкладки;
//! здесь только вывод и вопрос владельцу.
//!
//! Команда консоли — единственная работа этого файла, и она всегда идёт через
//! обязательное подтверждение дословной команды (`server_console_overlay`):
//! запрос хранит id машины, в момент подтверждения цель перепроверяется по
//! текущему выбору в конфиге, и запуск — только `server_start` с
//! `Job::Console`. Отмена выбрасывает запрос и не запускает ничего; в журнал
//! при этом ничего не пишется. Всё, что показывается и копируется из журнала,
//! консоли и «Хода работы», проходит через `anvil_servers::redact::mask`
//! (ядро дополнительно маскирует строки в `Sink`, здесь — второй рубеж,
//! чтобы неподмаскированная строка `$ команда` из старта задачи не ушла ни
//! на экран, ни в буфер обмена). Команда в самом подтверждении показывается
//! дословно — её набирает владелец, и журнал ею не является.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use anvil_core::servers::Job;
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Button, ConfirmDialog, DialogState, Mono, Note, Progress, SectionLabel, Spinner, TextInput, Tone, install_key_guard,
};
use gpui::prelude::*;
use gpui::{ClipboardItem, Context, Div, ElementId, Entity, FocusHandle, Stateful, Subscription, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// «Имя» в кавычках языка окна, как в egui-эталоне.
fn server_console_q(name: &str) -> String {
    if anvil_core::i18n::is_english() { format!("\"{name}\"") } else { format!("«{name}»") }
}

/// Маскирование секретов для показа и копирования (второй рубеж поверх ядра).
fn server_console_scrub(text: &str) -> String {
    anvil_servers::redact::mask(text)
}

/// Текст для буфера обмена: строки по отдельности смаскированы, join — `\n`.
fn server_console_copy_text<'a>(lines: impl Iterator<Item = &'a String>) -> String {
    lines.map(|line| server_console_scrub(line)).collect::<Vec<_>>().join("\n")
}

/// Цель подтверждения ещё та: машина с этим id выбрана сейчас и есть в конфиге.
/// Сменился выбор или машину убрали — команду выполнять нельзя.
fn server_console_target_ok(ask_machine: &str, selected: Option<&str>, exists: bool) -> bool {
    exists && selected == Some(ask_machine)
}

/// Запрос подтверждения команды консоли: id машины и команда дословно.
/// Без `Debug`: команда — текст владельца, в журнал и отладку ей не место.
#[derive(Clone)]
struct ConsoleAsk {
    machine: String,
    command: String,
}

/// Состояние консоли и журнала: поле команды, запрос подтверждения и ручки
/// фокуса по ключам. Живёт в `ShellView` полем `server_console`.
#[derive(Default)]
pub(super) struct State {
    /// Поле ввода команды: создаётся один раз при первом показе экрана.
    command_field: Option<Entity<TextInput>>,
    /// Текущий текст поля: `on_change` поля пишет сюда (приём холдера оболочки).
    command_text: Rc<RefCell<String>>,
    /// Enter в поле просил выполнить: флаг разбирает следующий рендер экрана
    /// (у поля нет доступа к окну вида, чтобы открыть диалог сразу).
    command_submit: Rc<RefCell<bool>>,
    /// Запрос подтверждения: команда ещё не запущена.
    ask: Option<ConsoleAsk>,
    pub(super) ask_state: DialogState,
    _ask_guard: Option<Subscription>,
    /// Ручки фокуса controls экрана по ключу: создаются один раз.
    dyn_focus: HashMap<String, FocusHandle>,
}

impl State {
    fn focus(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Перехватчик клавиш диалога — лениво, при первом показе экрана:
    /// `Default` состояния контекста оболочки ещё не имеет.
    fn ensure_guard(&mut self, cx: &mut Context<ShellView>) {
        if self._ask_guard.is_none() {
            self._ask_guard = Some(install_key_guard(self.ask_state.clone(), cx));
        }
    }

    /// Поднять запрос подтверждения: `true`, если команда непуста после trim.
    /// Пустая команда подтверждения не просит вовсе (как кнопка в egui).
    fn ask_for(&mut self, machine: &str, raw: &str) -> bool {
        let command = raw.trim();
        if command.is_empty() {
            self.ask = None;
            return false;
        }
        self.ask = Some(ConsoleAsk { machine: machine.to_owned(), command: command.to_owned() });
        true
    }

    /// Отменить запрос: команда не выполняется — только выбрасывается запрос.
    fn cancel_ask(&mut self) {
        self.ask = None;
    }

    /// Забрать запрос для запуска: второй раз забрать нечего.
    fn take_ask(&mut self) -> Option<ConsoleAsk> {
        self.ask.take()
    }

    /// Текст поля команды сейчас (для доступности кнопки).
    fn command_pending(&self) -> String {
        self.command_text.borrow().clone()
    }
}

impl ShellView {
    /// Поле команды консоли: сущность ввода набора, создаётся один раз.
    /// Текст уходит в общий холдер, вид будит `on_change`; Enter ставит флаг
    /// выполнения, который разбирает рендер экрана (у поля нет окна вида).
    fn server_console_field(&mut self, palette: Palette, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = &self.server_console.command_field {
            return field.clone();
        }
        let focus = self.server_console.focus(cx, "command");
        let texts = Rc::clone(&self.server_console.command_text);
        let submit = Rc::clone(&self.server_console.command_submit);
        let owner_change = cx.entity().downgrade();
        let owner_submit = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, t("Команда"), focus)
                .element_id(ElementId::from("shell-server-console-command"))
                .placeholder("uptime")
                .mono(true)
                .clearable(false)
                .on_change(move |value, _window, cx| {
                    *texts.borrow_mut() = value.to_owned();
                    let _ = owner_change.update(cx, |_this, cx| cx.notify());
                })
                .on_submit(move |_value, _window, cx| {
                    *submit.borrow_mut() = true;
                    let _ = owner_submit.update(cx, |_this, cx| cx.notify());
                })
        });
        self.server_console.command_field = Some(field.clone());
        field
    }

    /// Просят выполнить команду (кнопка или Enter): поднять подтверждение.
    /// Рабочие действия — только при `can_edit()` и выбранной свободной машине;
    /// сама команда здесь не запускается никогда.
    fn server_console_ask_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(machine) = self.server_machine() else { return };
        if self.servers.busy(&machine.id) {
            return;
        }
        let raw = self.server_console.command_pending();
        if self.server_console.ask_for(&machine.id, &raw) {
            self.server_console.ensure_guard(cx);
            self.server_console.ask_state.open(window, cx);
        }
        cx.notify();
    }

    /// Подтверждено владельцем: перепроверить цель и запустить через
    /// `server_start` — единственный путь. Поле очищается только при старте,
    /// как очищалось в egui после подтверждения.
    fn server_console_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = self.server_console.take_ask() else { return };
        let selected = self.server_machine().map(|m| m.id);
        let exists = self.config.servers.iter().any(|m| m.id == ask.machine);
        if !self.can_edit() || !server_console_target_ok(&ask.machine, selected.as_deref(), exists) {
            // Тост общий, без команды: машина сменилась под диалогом.
            self.push_toast(t("Машина изменилась: команду не выполнил").to_owned(), Tone::Warning, cx);
            return;
        }
        if self.server_start(&ask.machine, Job::Console { command: ask.command }, cx) {
            self.server_console.command_text.borrow_mut().clear();
            if let Some(field) = self.server_console.command_field.clone() {
                field.update(cx, |field, cx| field.set_value("", window, cx));
            }
            cx.notify();
        } else {
            self.push_toast(t("Подождите: на машине идёт работа.").to_owned(), Tone::Warning, cx);
        }
    }

    /// Скопировать смаскированный текст в буфер и сказать об этом тостом:
    /// в буфер уходит только `server_console_copy_text`, сырых строк — никогда.
    fn server_console_copy(&mut self, text: String, toast: &'static str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.push_toast(t(toast).to_owned(), Tone::Success, cx);
    }

    /// Строки вывода в прокручиваемой рамке: каждая — моноширинная, смаскированная.
    fn server_console_lines(&self, palette: Palette, id: &'static str, lines: &[String]) -> Stateful<Div> {
        let mut body =
            div().id(ElementId::from(id)).flex_1().min_h(px(0.0)).overflow_y_scroll().flex().flex_col().gap(px(2.0));
        for line in lines {
            body = body.child(Mono::decorative(palette, server_console_scrub(line)).color(palette.text));
        }
        body
    }

    /// Вкладка «Консоль»: команда от root — всегда через подтверждение дословно.
    pub(super) fn server_console(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.server_console.ensure_guard(cx);
        // Enter в поле: флаг поднят обработчиком поля — теперь, когда есть окно вида.
        if std::mem::take(&mut *self.server_console.command_submit.borrow_mut()) {
            self.server_console_ask_open(window, cx);
        }
        let editable = self.can_edit();
        let mut page = Self::page_base(palette).text_color(col(palette.text));
        let Some(machine) = self.server_machine() else {
            return page.child(Note::decorative(palette, t("Машина не выбрана")));
        };
        let busy = self.servers.busy(&machine.id);
        let pending = self.server_console.command_pending();
        let has_text = !pending.trim().is_empty();

        page = page.child(Note::decorative(
            palette,
            t("Команда выполняется на машине от root. Перед запуском Anvil покажет её дословно и спросит подтверждение."),
        ));
        if !editable {
            page = page.child(Note::decorative(palette, t("данные только для чтения: запись и команды отключены")));
        }
        let field = self.server_console_field(palette, cx);
        let run_focus = self.server_console.focus(cx, "run");
        let copy_focus = self.server_console.focus(cx, "console-copy");
        let lines: Vec<String> = self.servers.runtime(&machine.id).map_or_else(Vec::new, |r| r.console.clone());
        let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        row = row.child(div().flex_1().child(field));
        row = row.child(
            Button::secondary(palette, "shell-server-console-run", t("Выполнить…"))
                .disabled(!editable || busy || !has_text)
                .focus(run_focus)
                .on_click(cx, |this, window, cx| this.server_console_ask_open(window, cx)),
        );
        let copy_text = server_console_copy_text(lines.iter());
        row = row.child(
            Button::ghost(palette, "shell-server-console-copy", t("Скопировать"))
                .disabled(lines.is_empty())
                .focus(copy_focus)
                .on_click(cx, move |this, _window, cx| {
                    this.server_console_copy(copy_text.clone(), "Вывод консоли скопирован", cx);
                }),
        );
        page = page.child(row);
        if lines.is_empty() {
            page = page.child(Note::decorative(palette, t("Вывод команд появится здесь.")));
        } else {
            page = page.child(self.server_console_lines(palette, "shell-server-console-output", &lines));
        }
        page
    }

    /// Вкладка «Журнал»: выбор сервера даёт оркестратор (`server_module`),
    /// обновление — только `server_start` с `Job::Journal` при `can_edit()`.
    pub(super) fn server_journal(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.server_console.ensure_guard(cx);
        let editable = self.can_edit();
        let mut page = Self::page_base(palette).text_color(col(palette.text));
        let Some(machine) = self.server_machine() else {
            return page.child(Note::decorative(palette, t("Машина не выбрана")));
        };
        let Some(seen) = self.server_module() else {
            return page.child(Note::decorative(palette, t("Сначала поставьте сервер или проверьте машину.")));
        };
        let busy = self.servers.busy(&machine.id);
        let lines: Vec<String> = self.servers.runtime(&machine.id).map_or_else(Vec::new, |r| r.journal.clone());

        let refresh_focus = self.server_console.focus(cx, "journal-refresh");
        let copy_focus = self.server_console.focus(cx, "journal-copy");
        let machine_id = machine.id.clone();
        let module = seen.module.clone();
        let instance = seen.instance.clone();
        let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        row = row.child(
            Button::secondary(palette, "shell-server-journal-refresh", t("Обновить журнал"))
                .disabled(!editable || busy)
                .focus(refresh_focus)
                .on_click(cx, move |this, _window, cx| {
                    if !this.can_edit() {
                        return;
                    }
                    // Цель перепроверяется в момент нажатия: выбранный сервер
                    // и машина могли смениться после рендера.
                    let fresh = this.server_module();
                    if fresh.as_ref().is_some_and(|s| s.module == module && s.instance == instance)
                        && this.server_machine().is_some_and(|m| m.id == machine_id)
                    {
                        let _ = this.server_start(
                            &machine_id,
                            Job::Journal { module: module.clone(), instance: instance.clone() },
                            cx,
                        );
                    }
                    cx.notify();
                }),
        );
        row = row.child(Note::decorative(palette, t("Последние строки journalctl службы сервера.")));
        row = row.child(div().flex_1());
        let copy_text = server_console_copy_text(lines.iter());
        row = row.child(
            Button::ghost(palette, "shell-server-journal-copy", t("Скопировать"))
                .disabled(lines.is_empty())
                .focus(copy_focus)
                .on_click(cx, move |this, _window, cx| {
                    this.server_console_copy(copy_text.clone(), "Журнал скопирован", cx);
                }),
        );
        page = page.child(row);
        if lines.is_empty() {
            page = page.child(Note::decorative(palette, t("Журнал не загружен: нажмите «Обновить журнал».")));
        } else {
            page = page.child(self.server_console_lines(palette, "shell-server-journal-lines", &lines));
        }
        page
    }

    /// «Ход работы» открытой машины: занятость с долей или спиннером, строки
    /// журнала (смаскированы) и безопасное копирование всего хода.
    pub(super) fn server_log(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.server_console.ensure_guard(cx);
        let mut page = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let Some(machine) = self.server_machine() else {
            page = page.child(SectionLabel::decorative(palette, t("Ход работы")));
            return page.child(Note::decorative(palette, t("Машина не выбрана")));
        };
        let runtime = self.servers.runtime(&machine.id);
        // Клон строк: рендер не держит заимствование `self.servers` дольше чтения.
        let (busy_label, progress, lines): (Option<String>, Option<(u64, u64)>, Vec<String>) = match runtime {
            Some(r) => (r.busy.as_ref().map(ToString::to_string), r.progress, r.log.iter().cloned().collect()),
            None => (None, None, Vec::new()),
        };

        let copy_focus = self.server_console.focus(cx, "log-copy");
        let mut header = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
        header = header.child(SectionLabel::decorative(palette, t("Ход работы")));
        header = header.child(div().flex_1());
        if let Some(what) = &busy_label {
            match progress {
                Some((got, total)) if total > 0 => {
                    header = header.child(
                        Progress::new(
                            palette,
                            "shell-server-log-progress",
                            t("Ход работы"),
                            Some(got as f32 / total as f32),
                        )
                        .width(120.0),
                    );
                }
                _ => {
                    header = header.child(Spinner::new(palette, "shell-server-log-busy", t("Ход работы")).size(14.0));
                }
            }
            header = header.child(Note::decorative(palette, what.clone()));
        }
        let copy_text = server_console_copy_text(lines.iter());
        header = header.child(
            Button::ghost(palette, "shell-server-log-copy", t("Скопировать"))
                .disabled(lines.is_empty())
                .focus(copy_focus)
                .on_click(cx, move |this, _window, cx| {
                    this.server_console_copy(copy_text.clone(), "Ход работы скопирован", cx);
                }),
        );
        page = page.child(header);
        if lines.is_empty() {
            page = page.child(Note::decorative(palette, t("Здесь пойдёт ход установки и других дел на машине.")));
        } else {
            let mut body = div()
                .id(ElementId::from("shell-server-log-lines"))
                .h(px(140.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(2.0));
            for line in &lines {
                body = body.child(Mono::decorative(palette, server_console_scrub(line)).color(palette.text));
            }
            page = page.child(body);
        }
        page
    }

    /// Открыто ли подтверждение консоли: запрос жив и диалог показан.
    /// Оркестратор по этому зовёт `server_console_overlay` на корень.
    pub(super) fn server_console_open(&self) -> bool {
        self.server_console.ask.is_some() && self.server_console.ask_state.is_open()
    }

    /// Подтверждение команды консоли: команда дословно, отмена не запускает
    /// ничего. Цель перепроверяется при каждом рендере: машина убрана или
    /// выбор сменился — запрос выбрасывается без запуска и без журнала.
    pub(super) fn server_console_overlay(
        &mut self,
        mut root: Div,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.server_console_open() {
            return root;
        }
        let Some(ask) = self.server_console.ask.clone() else { return root };
        let selected = self.server_machine().map(|m| m.id);
        let target = self.config.servers.iter().find(|m| m.id == ask.machine).cloned();
        let Some(target) = target.filter(|_| server_console_target_ok(&ask.machine, selected.as_deref(), true)) else {
            self.server_console.cancel_ask();
            return root;
        };
        let lang = self.lang();
        let heading = format!("{} {}?", t("Выполнить на"), server_console_q(&target.name));
        let lines = [
            format!(
                "{} {} {}",
                t("Будет выполнено на машине"),
                server_console_q(&target.name),
                t("от root, дословно так:")
            ),
            ask.command.clone(),
        ];
        let focus_close = self.server_console.focus(cx, "ask-close");
        let focus_cancel = self.server_console.focus(cx, "ask-cancel");
        let focus_confirm = self.server_console.focus(cx, "ask-confirm");
        root = root.child(
            ConfirmDialog::at(
                palette,
                lang,
                ElementId::from("shell-server-console-ask"),
                heading,
                t("Выполнить"),
                false,
            )
            .state(self.server_console.ask_state.clone())
            .lines(lines)
            .focus_close(focus_close)
            .focus_cancel(focus_cancel)
            .focus_confirm(focus_confirm)
            .on_confirm(cx, |this, window, cx| {
                this.server_console_confirm(window, cx);
            })
            .on_cancel(cx, |this, _window, cx| {
                this.server_console.cancel_ask();
                cx.notify();
            })
            .on_close(cx, |this, _window, cx| {
                this.server_console.cancel_ask();
                cx.notify();
            }),
        );
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_command_asks_for_no_confirmation() {
        let mut state = State::default();
        assert!(!state.ask_for("m1", ""));
        assert!(!state.ask_for("m1", "  \t "));
        assert!(state.ask.is_none());
    }

    #[test]
    fn ask_trims_and_remembers_the_target_machine() {
        let mut state = State::default();
        assert!(state.ask_for("m1", "  uptime  "));
        let ask = state.ask.as_ref().expect("запрос поднят");
        assert_eq!(ask.machine, "m1");
        assert_eq!(ask.command, "uptime");
    }

    #[test]
    fn cancel_runs_nothing_and_leaves_no_ask() {
        // Отмена: запрос выбрасывается; взять для запуска уже нечего, текста
        // поля отмена не трогает (как в egui: набранное остаётся на экране).
        let mut state = State::default();
        *state.command_text.borrow_mut() = "uptime".to_owned();
        assert!(state.ask_for("m1", "uptime"));
        state.cancel_ask();
        assert!(state.ask.is_none());
        assert!(state.take_ask().is_none());
        assert_eq!(state.command_pending(), "uptime");
    }

    #[test]
    fn a_consumed_ask_cannot_run_twice() {
        let mut state = State::default();
        assert!(state.ask_for("m1", "uptime"));
        assert!(state.take_ask().is_some());
        assert!(state.take_ask().is_none());
    }

    #[test]
    fn the_target_must_still_be_the_selected_existing_machine() {
        assert!(server_console_target_ok("m1", Some("m1"), true));
        // Выбор сменился под открытым диалогом — выполнять нельзя.
        assert!(!server_console_target_ok("m1", Some("m2"), true));
        assert!(!server_console_target_ok("m1", None, true));
        // Машину убрали из конфига — тоже нельзя, даже если id «выбран».
        assert!(!server_console_target_ok("m1", Some("m1"), false));
    }

    #[test]
    fn copied_text_never_carries_a_secret() {
        let fake = "demo-secret-value-1234";
        let lines = vec![
            format!("$ echo token={fake}"),
            format!("Authorization: Bearer {fake}"),
            "обычная строка вывода".to_owned(),
        ];
        let copied = server_console_copy_text(lines.iter());
        assert!(!copied.contains(fake), "секрет не должен попасть в буфер обмена");
        assert!(copied.contains("обычная строка вывода"));
        assert_eq!(copied.lines().count(), 3);
    }

    #[test]
    fn scrub_is_idempotent_on_already_masked_text() {
        // Ядро уже замаскировало строку в журнале: повторный проход безвреден.
        let masked = server_console_scrub("token=demo-secret-value-1234");
        assert_eq!(masked, "token=…");
        assert_eq!(server_console_scrub(&masked), masked);
    }
}
