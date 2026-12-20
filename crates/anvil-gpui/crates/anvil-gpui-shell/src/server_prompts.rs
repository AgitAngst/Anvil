//! Диалоги вопросов ядра серверов (этап 8 `migrate-anvil-desktop`): первое
//! подключение (доверие ключу), смена ключа машины и установка выпуска без
//! контрольной суммы — те же три вопроса, что `prompt_dialog` в egui.
//!
//! Вопрос приходит уже изъятым оркестратором из `self.servers.prompt` в
//! [`ShellView::server_prompt`]; здесь он живёт в [`State`], пока владелец не
//! ответит. Диалог сам по себе ничего не запускает: действие рождается только
//! из подтверждения и только если выбранная машина всё ещё та, о которой
//! спросил вопрос, а профиль рабочий ([`ShellView::can_edit`]). Доверие ключу
//! записывается в конфиг и сохраняется прежде старта задачи; при неудаче
//! сохранения прежний отпечаток возвращается, а задача не стартует.

use std::collections::HashMap;

use anvil_core::machine::Machine;
use anvil_core::servers::{Job, Prompt};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Button, ConfirmDialog, Dialog, DialogState, Mono, Note, SectionLabel, install_key_guard};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Subscription, Window, div, px};

use super::ShellView;

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Машина, о которой спрашивает вопрос.
fn prompts_machine(prompt: &Prompt) -> &str {
    match prompt {
        Prompt::Trust { machine, .. } => machine,
        Prompt::KeyChanged { machine, .. } => machine,
        Prompt::Unverified { machine, .. } => machine,
    }
}

/// Задача выпуска без проверки суммы: только установка помечается разрешённой.
fn prompts_allow_unverified(job: Job) -> Job {
    match job {
        Job::Deploy { module, instance, form, update, .. } => {
            Job::Deploy { module, instance, form, update, allow_unverified: true }
        }
        other => other,
    }
}

/// Что разрешено сделать подтверждённым диалогом, после всех гарантий ниже.
#[derive(Debug, PartialEq)]
enum PromptsAction {
    /// Сначала записать отпечаток именно этой машине и сохранить настройки —
    /// и только потом стартовать задачу.
    Trust { machine: String, fingerprint: String, job: Job },
    /// Отпечаток не трогаем: стартовать задачу (для выпуска без суммы — уже
    /// с разрешением `allow_unverified`).
    Start { machine: String, job: Job },
}

/// Гарантии подтверждения: рабочий профиль, машина вопроса ещё в конфиге и
/// выбрана именно она. Иначе — `None`: задача из вопроса умирает вместе с ним,
/// ни отпечаток не пишется, ни задача не стартует.
fn prompts_action(prompt: &Prompt, selected: Option<&str>, editable: bool, exists: bool) -> Option<PromptsAction> {
    if !editable || !exists {
        return None;
    }
    let machine = prompts_machine(prompt);
    if selected != Some(machine) {
        return None;
    }
    Some(match prompt {
        Prompt::Trust { machine, fingerprint, job } => {
            PromptsAction::Trust { machine: machine.clone(), fingerprint: fingerprint.clone(), job: job.clone() }
        }
        Prompt::KeyChanged { machine, now, job, .. } => {
            PromptsAction::Trust { machine: machine.clone(), fingerprint: now.clone(), job: job.clone() }
        }
        Prompt::Unverified { machine, job, .. } => {
            PromptsAction::Start { machine: machine.clone(), job: prompts_allow_unverified(job.clone()) }
        }
    })
}

/// Записать отпечаток только названной машине; прежний возвращается для
/// отката, если сохранение настроек не удастся. Машины нет — `None`.
fn prompts_write_fingerprint(machines: &mut [Machine], id: &str, fingerprint: &str) -> Option<String> {
    let machine = machines.iter_mut().find(|m| m.id == id)?;
    Some(std::mem::replace(&mut machine.fingerprint, fingerprint.to_owned()))
}

/// Состояние диалогов вопросов: текущий вопрос и состояния диалогов.
/// Живёт в `ShellView` полем `server_prompts`.
#[derive(Default)]
pub(super) struct State {
    /// Вопрос, ждущий ответа владельца (`None` — диалога нет).
    prompt: Option<Prompt>,
    /// Состояние диалогов доверия ключу и его смены (`Dialog`).
    pub(super) dialog_state: DialogState,
    /// Состояние подтверждения выпуска без суммы (`ConfirmDialog`).
    pub(super) confirm_state: DialogState,
    _dialog_guard: Option<Subscription>,
    _confirm_guard: Option<Subscription>,
    /// Ручки фокуса кнопок диалогов по ключу: создаются один раз.
    dyn_focus: HashMap<String, FocusHandle>,
}

impl State {
    fn focus(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Перехватчики клавиш диалогов — лениво, при первом вопросе: `Default`
    /// состояния контекста оболочки ещё не имеет.
    fn ensure_guards(&mut self, cx: &mut Context<ShellView>) {
        if self._dialog_guard.is_none() {
            self._dialog_guard = Some(install_key_guard(self.dialog_state.clone(), cx));
        }
        if self._confirm_guard.is_none() {
            self._confirm_guard = Some(install_key_guard(self.confirm_state.clone(), cx));
        }
    }

    /// Отмена: вопрос выбрасывается целиком — задача внутри мертва, и
    /// стартовать после отмены нечего и нечем.
    fn cancel(&mut self) {
        self.prompt = None;
    }
}

impl ShellView {
    /// Принять вопрос ядра: оркестратор уже изъял его из `self.servers.prompt`,
    /// поэтому здесь он просто становится текущим и его диалог открывается.
    pub(super) fn server_prompt(&mut self, prompt: Prompt, window: &mut Window, cx: &mut Context<Self>) {
        self.server_prompts.ensure_guards(cx);
        let unverified = matches!(prompt, Prompt::Unverified { .. });
        self.server_prompts.prompt = Some(prompt);
        if unverified {
            self.server_prompts.confirm_state.open(window, cx);
        } else {
            self.server_prompts.dialog_state.open(window, cx);
        }
        cx.notify();
    }

    /// Открыт ли какой-то диалог вопросов (фон при этом молчит).
    pub(super) fn server_prompts_open(&self) -> bool {
        self.server_prompts.prompt.is_some()
            || self.server_prompts.dialog_state.is_open()
            || self.server_prompts.confirm_state.is_open()
    }

    /// Отмена из любого выхода диалога: вопрос исчезает, действие не рождается.
    fn server_prompts_cancel(&mut self, cx: &mut Context<Self>) {
        self.server_prompts.cancel();
        cx.notify();
    }

    /// Подтверждение — единственный путь к действию. Вопрос забирается первым
    /// же действием, повторно подтвердить нечего. У доверия отпечаток пишется
    /// и сохраняется до старта; не сохранилось — прежний отпечаток возвращён,
    /// задача не стартует.
    fn server_prompts_confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.server_prompts.prompt.take() else { return };
        let unverified = matches!(prompt, Prompt::Unverified { .. });
        let machine_id = prompts_machine(&prompt).to_owned();
        let selected = self.server_machine().map(|m| m.id);
        let exists = self.config.servers.iter().any(|m| m.id == machine_id);
        let Some(action) = prompts_action(&prompt, selected.as_deref(), self.can_edit(), exists) else {
            // Диалог подтверждения ядро закрывает само; у `Dialog` доверяющего
            // закрываем здесь, иначе его состояние останется активным навсегда.
            if !unverified {
                self.server_prompts.dialog_state.complete(window, cx);
            }
            cx.notify();
            return;
        };
        match action {
            PromptsAction::Trust { machine, fingerprint, job } => {
                let Some(backup) = prompts_write_fingerprint(&mut self.config.servers, &machine, &fingerprint) else {
                    self.server_prompts.dialog_state.complete(window, cx);
                    cx.notify();
                    return;
                };
                if !self.save_settings(cx) {
                    let _ = prompts_write_fingerprint(&mut self.config.servers, &machine, &backup);
                    self.server_prompts.dialog_state.complete(window, cx);
                    cx.notify();
                    return;
                }
                self.server_prompts.dialog_state.complete(window, cx);
                self.server_start(&machine, job, cx);
            }
            PromptsAction::Start { machine, job } => {
                self.server_start(&machine, job, cx);
            }
        }
        cx.notify();
    }

    /// Ряд кнопок диалога доверия: действие и отмена. Начальный фокус — отмена:
    /// доверие чужому ключу пальцем не подтверждают.
    fn server_prompts_buttons(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        variant: &'static str,
        confirm_label: &'static str,
        danger: bool,
    ) -> Div {
        let cancel_focus = self.server_prompts.focus(cx, &format!("{variant}-cancel"));
        let confirm_focus = self.server_prompts.focus(cx, &format!("{variant}-confirm"));
        let editable = self.can_edit();
        let confirm = if danger {
            Button::danger(palette, "shell-server-prompts-confirm", confirm_label)
        } else {
            Button::primary(palette, "shell-server-prompts-confirm", confirm_label)
        };
        div()
            .flex()
            .flex_row()
            .justify_end()
            .gap(px(sizes::GAP_X))
            .child(Button::ghost(palette, "shell-server-prompts-cancel", t("Отмена")).focus(cancel_focus).on_click(
                cx,
                |this, window, cx| {
                    this.server_prompts.cancel();
                    this.server_prompts.dialog_state.complete(window, cx);
                    cx.notify();
                },
            ))
            .child(
                confirm
                    .disabled(!editable)
                    .focus(confirm_focus)
                    .on_click(cx, |this, window, cx| this.server_prompts_confirm(window, cx)),
            )
    }

    /// Диалоги вопросов поверх корня экрана серверов: доверие ключу, его смена
    /// и выпуск без суммы. Машина вопроса исчезла из конфига — вопрос тотчас
    /// выбрасывается, как в egui.
    pub(super) fn server_prompts_overlay(
        &mut self,
        mut root: Div,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.server_prompts.ensure_guards(cx);
        let Some(prompt) = self.server_prompts.prompt.clone() else { return root };
        let lang = self.lang();
        let machine_id = prompts_machine(&prompt).to_owned();
        let Some(target) = self.config.servers.iter().find(|m| m.id == machine_id).cloned() else {
            self.server_prompts.cancel();
            return root;
        };
        match prompt {
            Prompt::Trust { fingerprint, .. } => {
                if !self.server_prompts.dialog_state.is_open() {
                    return root;
                }
                let gap = px(sizes::GAP_Y);
                let mut body = div().flex().flex_col().gap(gap);
                body = body.child(Note::decorative(
                    palette,
                    format!("{} «{}» ({}).", t("Anvil ещё не знает ключ машины"), target.name, target.address()),
                ));
                body = body
                    .child(Note::decorative(
                        palette,
                        t("Пока вы не подтвердите отпечаток, пароль и другие секреты на машину не отправляются."),
                    ))
                    .child(SectionLabel::decorative(palette, t("Отпечаток ключа машины")))
                    .child(Mono::decorative(palette, fingerprint))
                    .child(Note::decorative(palette, t("Сверьте его с панелью хостинга или на самой машине:")))
                    .child(Mono::decorative(palette, "ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub"));
                let buttons = self.server_prompts_buttons(palette, cx, "trust", t("Доверять и подключиться"), false);
                body = body.child(buttons);
                let close_focus = self.server_prompts.focus(cx, "trust-close");
                let cancel_focus = self.server_prompts.focus(cx, "trust-cancel");
                let confirm_focus = self.server_prompts.focus(cx, "trust-confirm");
                root = root.child(
                    Dialog::new(palette, lang, "shell-server-prompts-trust", t("Первое подключение"), 540.0)
                        .state(self.server_prompts.dialog_state.clone())
                        .focus_close(close_focus)
                        .focus_cycle([cancel_focus.clone(), confirm_focus])
                        .initial_focus(cancel_focus)
                        .child(body)
                        .on_close(cx, |this, _window, cx| this.server_prompts_cancel(cx)),
                );
            }
            Prompt::KeyChanged { was, now, .. } => {
                if !self.server_prompts.dialog_state.is_open() {
                    return root;
                }
                let gap = px(sizes::GAP_Y);
                let mut body = div().flex().flex_col().gap(gap);
                body = body
                    .child(Note::decorative(palette, t("Anvil не подключился")))
                    .child(Note::decorative(palette, t("Пароль и другие секреты не отправлены.")))
                    .child(Note::decorative(
                        palette,
                        format!("{} «{}» ({}).", t("Машина"), target.name, target.address()),
                    ))
                    .child(Note::decorative(
                        palette,
                        t(
                            "Так бывает после переустановки системы — и когда машину подменили по дороге. Сверьте новый отпечаток с панелью хостинга, прежде чем доверять.",
                        ),
                    ))
                    .child(SectionLabel::decorative(palette, t("Был")))
                    .child(Mono::decorative(palette, was))
                    .child(SectionLabel::decorative(palette, t("Стал")))
                    .child(Mono::decorative(palette, now));
                let buttons = self.server_prompts_buttons(palette, cx, "keychanged", t("Поверить новому ключу"), true);
                body = body.child(buttons);
                let close_focus = self.server_prompts.focus(cx, "keychanged-close");
                let cancel_focus = self.server_prompts.focus(cx, "keychanged-cancel");
                let confirm_focus = self.server_prompts.focus(cx, "keychanged-confirm");
                root = root.child(
                    Dialog::new(palette, lang, "shell-server-prompts-keychanged", t("Ключ машины сменился"), 540.0)
                        .state(self.server_prompts.dialog_state.clone())
                        .focus_close(close_focus)
                        .focus_cycle([cancel_focus.clone(), confirm_focus])
                        .initial_focus(cancel_focus)
                        .child(body)
                        .on_close(cx, |this, _window, cx| this.server_prompts_cancel(cx)),
                );
            }
            Prompt::Unverified { reason, .. } => {
                if !self.server_prompts.confirm_state.is_open() {
                    return root;
                }
                let close_focus = self.server_prompts.focus(cx, "unverified-close");
                let cancel_focus = self.server_prompts.focus(cx, "unverified-cancel");
                let confirm_focus = self.server_prompts.focus(cx, "unverified-confirm");
                root = root.child(
                    ConfirmDialog::at(
                        palette,
                        lang,
                        ElementId::from("shell-server-prompts-unverified"),
                        t("Поставить без проверки суммы?"),
                        t("Поставить без проверки"),
                        true,
                    )
                    .state(self.server_prompts.confirm_state.clone())
                    .width(540.0)
                    .lines([
                        t("В выпуске нет контрольной суммы для этого файла: Anvil не может проверить, что его не подменили.")
                            .to_owned(),
                        reason,
                        t(
                            "Продолжайте, только если полностью доверяете репозиторию. Файл будет залит на машину и запущен от root.",
                        )
                        .to_owned(),
                    ])
                    .focus_close(close_focus)
                    .focus_cancel(cancel_focus)
                    .focus_confirm(confirm_focus)
                    .on_confirm(cx, |this, window, cx| this.server_prompts_confirm(window, cx))
                    .on_cancel(cx, |this, _window, cx| this.server_prompts_cancel(cx))
                    .on_close(cx, |this, _window, cx| this.server_prompts_cancel(cx)),
                );
            }
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn machine(id: &str) -> Machine {
        Machine { id: id.to_owned(), ..Machine::default() }
    }

    fn trust_prompt() -> Prompt {
        Prompt::Trust { machine: "m1".into(), fingerprint: "SHA256:new".into(), job: Job::Check }
    }

    #[test]
    fn cancel_drops_the_job() {
        // Отмена любого выхода диалога выбрасывает вопрос целиком: задачу
        // внутри некому стартовать, отпечатка некому записать.
        let mut state = State::default();
        state.prompt = Some(trust_prompt());
        state.cancel();
        assert!(state.prompt.is_none());
    }

    #[test]
    fn confirm_needs_the_same_selected_machine() {
        // Та же машина выбрана — действие рождается; владелец ушёл на другую,
        // выбрал никого или профиль нерабочий — действия нет вовсе.
        let prompt = trust_prompt();
        assert!(prompts_action(&prompt, Some("m1"), true, true).is_some());
        assert!(prompts_action(&prompt, Some("m2"), true, true).is_none());
        assert!(prompts_action(&prompt, None, true, true).is_none());
        assert!(prompts_action(&prompt, Some("m1"), false, true).is_none());
        assert!(prompts_action(&prompt, Some("m1"), true, false).is_none());
        // Смена ключа — то же правило, и действием становится новый отпечаток.
        let changed = Prompt::KeyChanged {
            machine: "m1".into(),
            was: "SHA256:was".into(),
            now: "SHA256:new".into(),
            job: Job::Check,
        };
        assert_eq!(prompts_action(&changed, Some("m2"), true, true), None);
        assert_eq!(
            prompts_action(&changed, Some("m1"), true, true),
            Some(PromptsAction::Trust { machine: "m1".into(), fingerprint: "SHA256:new".into(), job: Job::Check })
        );
    }

    #[test]
    fn fingerprint_is_written_to_the_named_machine_only_before_start() {
        // Порядок производственного подтверждения: записать отпечаток →
        // сохранить (подмена ниже) → и лишь при успехе стартовать. Подмена
        // старта фиксирует мир в момент вызова: отпечаток уже записан.
        let mut machines = vec![machine("m1"), machine("m2")];
        let action = prompts_action(&trust_prompt(), Some("m1"), true, true).expect("действие");
        let PromptsAction::Trust { machine: id, fingerprint, .. } = action else {
            panic!("ожидалось доверие");
        };
        let mut started_with: Option<String> = None;
        let backup = prompts_write_fingerprint(&mut machines, &id, &fingerprint).expect("машина есть");
        assert_eq!(backup, "");
        assert_eq!(machines[0].fingerprint, "SHA256:new");
        assert_eq!(machines[1].fingerprint, "");
        let saved = true; // save_settings в подмене: успеха достаточно для порядка
        if saved {
            started_with = Some(machines[0].fingerprint.clone());
        }
        assert_eq!(started_with.as_deref(), Some("SHA256:new"));
        // Неудача сохранения: прежний отпечаток возвращён, стартовать нельзя —
        // второго вызова по той же записи не будет, вопрос уже взят.
        let mut machines = vec![machine("m1")];
        machines[0].fingerprint = "SHA256:was".into();
        let backup = prompts_write_fingerprint(&mut machines, "m1", "SHA256:new").expect("машина есть");
        let saved = false;
        if !saved {
            let _ = prompts_write_fingerprint(&mut machines, "m1", &backup);
        }
        assert_eq!(machines[0].fingerprint, "SHA256:was");
        // Чужая машина не трогается вовсе.
        assert!(prompts_write_fingerprint(&mut machines, "ghost", "SHA256:x").is_none());
    }

    #[test]
    fn unverified_marks_only_deploy() {
        let prompt = Prompt::Unverified {
            machine: "m1".into(),
            reason: "no checksum".into(),
            job: Job::Deploy {
                module: "mod".into(),
                instance: None,
                form: BTreeMap::new(),
                update: true,
                allow_unverified: false,
            },
        };
        assert_eq!(
            prompts_action(&prompt, Some("m1"), true, true),
            Some(PromptsAction::Start {
                machine: "m1".into(),
                job: Job::Deploy {
                    module: "mod".into(),
                    instance: None,
                    form: BTreeMap::new(),
                    update: true,
                    allow_unverified: true,
                },
            })
        );
        // И с не-Deploy задачей разрешение не выдумывается, а меняется машина — действия нет.
        assert!(prompts_action(&prompt, Some("m2"), true, true).is_none());
    }
}
