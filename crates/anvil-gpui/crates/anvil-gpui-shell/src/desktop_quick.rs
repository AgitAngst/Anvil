//! Быстрый запуск рабочего профиля: глобальное сочетание
//! (`anvil_platform::hotkey`), открытие палитры в том же окне и возврат
//! прежнего состояния окна после неё.
//!
//! Подключение к `ShellView`:
//! - поле `desktop_quick: desktop_quick::State` в `ShellView`;
//! - один раз после `attach_working` (только `--working` и `can_edit()`):
//!   `desktop_quick_init(window, cx)`;
//! - после сохранения настроек и по `F5`: `desktop_quick_sync(cx)`;
//! - из трея и по сочетанию: `desktop_quick_open(window, cx)` (сочетание
//!   вызывает его само через фоновую задачу ниже; из трея зовёт меню);
//! - статус для настроек: `desktop_hotkey_state()`;
//! - `desktop_quick_finish(activated, window, cx)` — сразу после того, как
//!   палитра уже закрыта/отменена её собственными путями (`close_palette` в
//!   `activate_palette`, `cancel_palette` при Esc/крестике/щелчке мимо), до
//!   действия выбранной строки. Сама палитру не закрывает и без активной
//!   сессии быстрого запуска ничего не делает, поэтому звать можно
//!   безусловно из обоих путей.
//!
//! Поведение `finish`: окно не создаётся и не перестраивается — прежние
//! положение и рамка на месте. Отмена (`activated == false`): если окно было
//! спрятано в трей — спрятать обратно (`desktop_tray`), иначе вернуть фокус
//! элементу, сфокусированному до открытия. Активация при спрятанном окне и
//! `config.quick.close_after` — тоже спрятать обратно; без `close_after`
//! окно остаётся показанным. Активация в видимом окне фокус не трогает:
//! закрытие палитры и действие строки ведут его сами.
use super::{Context, FocusHandle, ShellView, Task, Tone, Window};
use anvil_platform::hotkey::{self, Combo, Hotkey};
use std::sync::Arc;

pub(super) struct State {
    hotkey: Option<Hotkey>,
    /// Канал пробуждений от потока сочетания к фоновой задаче окна.
    wake_tx: Option<async_channel::Sender<()>>,
    wake_rx: Option<async_channel::Receiver<()>>,
    task: Option<Task<()>>,
    /// Сочетание уже передано потоку: повторный `sync` с тем же ничего не
    /// делает (`set` возвращает состояние в `Pending` — лишний кадр/тост).
    applied: Option<Combo>,
    seen: hotkey::State,
    session: Option<Session>,
}

struct Session {
    was_hidden: bool,
    saved_focus: Option<FocusHandle>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            hotkey: None,
            wake_tx: None,
            wake_rx: None,
            task: None,
            applied: None,
            seen: hotkey::State::Invalid,
            session: None,
        }
    }
}

/// Что завершение быстрого запуска делает с окном.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FinishAction {
    /// Спрятать окно обратно в трей.
    Hide,
    /// Вернуть фокус элементу до открытия.
    RestoreFocus,
    /// Оставить как есть (окно показано, фокус ведёт вызывающий).
    Keep,
}

fn finish_action(was_hidden: bool, activated: bool, close_after: bool) -> FinishAction {
    if was_hidden && (!activated || close_after) {
        return FinishAction::Hide;
    }
    if !activated {
        return FinishAction::RestoreFocus;
    }
    FinishAction::Keep
}

/// Желаемое сочетание из настроек: пустая/неразобранная строка — выключено.
fn desired_combo(text: &str) -> Option<Combo> {
    Combo::parse(text.trim())
}

impl State {
    fn hotkey_state(&self) -> hotkey::State {
        self.hotkey.as_ref().map_or(hotkey::State::Invalid, Hotkey::state)
    }

    fn is_active(&self) -> bool {
        self.session.is_some()
    }

    /// Запустить поток сочетания, если его ещё нет. Фоновую задачу окна
    /// ставит `ensure_listener` — там уже есть `window`.
    fn spawn_hotkey(&mut self, combo: Option<Combo>) {
        if self.hotkey.is_some() {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        let wake_tx = tx.clone();
        let wake = Arc::new(move || {
            let _ = wake_tx.try_send(());
        });
        self.hotkey = Some(Hotkey::spawn(combo, wake));
        self.wake_tx = Some(tx);
        self.wake_rx = Some(rx);
        self.applied = combo;
        self.seen = self.hotkey_state();
    }

    /// Начать фоновую задачу, которая по пробуждению потока разбирает
    /// нажатия и смены состояния. Нажатия, накопленные до старта задачи,
    /// отбрасываются: они относятся к прошлым открытиям.
    fn ensure_listener(&mut self, window: &mut Window, cx: &mut Context<ShellView>) {
        if self.task.is_some() {
            return;
        }
        let Some(rx) = self.wake_rx.take() else { return };
        if let Some(hotkey) = &self.hotkey {
            while hotkey.pressed.try_recv().is_ok() {}
        }
        self.task = Some(cx.spawn_in(window, async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this.update_in(cx, |view, window, cx| view.desktop_quick_poll(window, cx)).is_err() {
                    break;
                }
            }
        }));
    }
}

impl ShellView {
    /// Команда открывает страницу или диалог в самом Anvil.
    pub(super) fn desktop_quick_keep(&mut self) {
        self.desktop_quick.session = None;
    }
    /// Регистрация сочетания. Один раз после `attach_working`; в демо,
    /// `--config` и заблокированном профиле системных действий нет.
    pub(super) fn desktop_quick_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let combo = desired_combo(&self.config.quick.hotkey);
        if self.desktop_quick.hotkey.is_none() {
            self.desktop_quick.spawn_hotkey(combo);
        }
        self.desktop_quick.ensure_listener(window, cx);
    }

    /// Перечитать сочетание после сохранения настроек и по `F5`. Если
    /// профиля ещё не было (например, `F5` снял блокировку записи), поток
    /// запускается здесь, а задачу окна поднимет init/open с `window`.
    pub(super) fn desktop_quick_sync(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() || self.desktop_settings.recording {
            // Профиль заблокирован или идёт запись сочетания: регистрацию не
            // держим. В демо/`--config` потока и так нет — тихий выход.
            if self.desktop_quick.applied.is_some()
                && let Some(hotkey) = &self.desktop_quick.hotkey
            {
                hotkey.set(None);
                self.desktop_quick.applied = None;
                self.desktop_quick.seen = hotkey::State::Invalid;
            }
            return;
        }
        let combo = desired_combo(&self.config.quick.hotkey);
        if self.desktop_quick.hotkey.is_none() {
            self.desktop_quick.spawn_hotkey(combo);
            return;
        }
        if self.desktop_quick.applied == combo {
            return;
        }
        if let Some(hotkey) = &self.desktop_quick.hotkey {
            hotkey.set(combo);
        }
        self.desktop_quick.applied = combo;
        // Состояние сменится в потоке и придёт пробуждением; до него
        // `seen` оставляем прежним, чтобы `Busy` не прозвучал до времени.
        cx.notify();
    }

    /// Состояние глобального сочетания для настроек и трея.
    pub(super) fn desktop_hotkey_state(&self) -> hotkey::State {
        self.desktop_quick.hotkey_state()
    }

    /// Идёт ли сейчас быстрый запуск (палитра открыта именно по сочетанию
    /// или из трея, а не по `Ctrl+K`).
    pub(super) fn desktop_quick_active(&self) -> bool {
        self.desktop_quick.is_active()
    }

    /// Открыть быстрый запуск в том же окне: если окно спрятано в трей —
    /// показать его же, прежнее положение и рамку не трогая. Повторный
    /// вызов при уже открытом быстром запуске — отмена (как повтор
    /// сочетания в egui-оболочке).
    pub(super) fn desktop_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desktop_quick_active() {
            self.close_palette(window, cx);
            self.desktop_quick_finish(false, window, cx);
            return;
        }
        if self.any_dialog_open() {
            // Обычная палитра уже открыта (Ctrl+K): просто показать окно.
            if self.desktop_hidden() {
                self.desktop_show(window, cx);
            }
            cx.activate(true);
            window.activate_window();
            return;
        }
        self.desktop_quick.ensure_listener(window, cx);
        let was_hidden = self.desktop_hidden();
        let saved_focus = window.focused(cx);
        if was_hidden {
            self.desktop_show(window, cx);
        }
        self.desktop_quick.session = Some(Session { was_hidden, saved_focus });
        cx.activate(true);
        window.activate_window();
        self.open_palette(window, cx);
    }

    /// Завершить быстрый запуск после того, как палитру закрыли её пути.
    /// `activated` — строку выбрали (`true`) или отменили (`false`).
    /// Без активной сессии — ничего (обычная палитра по `Ctrl+K`).
    pub(super) fn desktop_quick_finish(&mut self, activated: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.desktop_quick.session.take() else { return };
        match finish_action(session.was_hidden, activated, self.config.quick.close_after) {
            FinishAction::Hide => {
                let _ = self.desktop_hide(window, cx);
            }
            FinishAction::RestoreFocus => {
                if let Some(handle) = session.saved_focus {
                    handle.focus(window, cx);
                }
            }
            FinishAction::Keep => {}
        }
        cx.notify();
    }

    /// Разобрать пробуждение потока сочетания: нажатия переключают быстрый
    /// запуск, смена состояния до `Busy` — одно предупреждение (занятое
    /// сочетание видно и в меню трея, тост — только переход).
    fn desktop_quick_poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (presses, state, changed, keys) = match &self.desktop_quick.hotkey {
            Some(hotkey) => {
                let mut presses = 0usize;
                while hotkey.pressed.try_recv().is_ok() {
                    presses += 1;
                }
                let state = hotkey.state();
                let changed = state != self.desktop_quick.seen;
                let keys = hotkey.combo().map(|c| c.keys().join("+")).unwrap_or_default();
                (presses, state, changed, keys)
            }
            None => return,
        };
        self.desktop_quick.seen = state.clone();
        if presses > 0 {
            cx.activate(true);
            window.activate_window();
        }
        if changed && state == hotkey::State::Busy {
            let text = format!(
                "{keys}: {}",
                anvil_core::i18n::t("сочетание занято другой программой — выберите другое: Настройки → Запуск")
            );
            self.push_toast(text, Tone::Warning, cx);
        }
        for _ in 0..presses {
            self.desktop_quick_open(window, cx);
        }
        if changed || presses > 0 {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_restores_hidden_window_and_visible_focus() {
        assert_eq!(finish_action(true, false, true), FinishAction::Hide);
        assert_eq!(finish_action(true, false, false), FinishAction::Hide);
        assert_eq!(finish_action(false, false, true), FinishAction::RestoreFocus);
        assert_eq!(finish_action(false, false, false), FinishAction::RestoreFocus);
    }

    #[test]
    fn activation_hides_only_when_close_after() {
        assert_eq!(finish_action(true, true, true), FinishAction::Hide);
        assert_eq!(finish_action(true, true, false), FinishAction::Keep);
        assert_eq!(finish_action(false, true, true), FinishAction::Keep);
        assert_eq!(finish_action(false, true, false), FinishAction::Keep);
    }

    #[test]
    fn desired_combo_from_settings_text() {
        assert_eq!(
            desired_combo("Ctrl+Alt+Space").map(|c| c.keys()),
            Some(["Ctrl", "Alt", "Space"].map(String::from).to_vec())
        );
        // Пусто или без модификатора — быстрый запуск по сочетанию выключен,
        // а не «горячая клавиша есть».
        assert_eq!(desired_combo(""), None);
        assert_eq!(desired_combo("  "), None);
        assert_eq!(desired_combo("Space"), None);
        assert_eq!(desired_combo("Ctrl+Alt+Space+K"), None);
    }

    #[test]
    fn default_state_is_inactive_and_unregistered() {
        let state = State::default();
        assert!(!state.is_active());
        assert_eq!(state.hotkey_state(), hotkey::State::Invalid);
    }
}
