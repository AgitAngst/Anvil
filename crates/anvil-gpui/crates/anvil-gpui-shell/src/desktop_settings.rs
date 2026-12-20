//! Настройки интерфейса этапа 9 (задачи 9.1–9.3): рабочее поле глобального
//! сочетания быстрого запуска — запись следующего нажатия и видимое
//! состояние регистрации (`desktop_hotkey_state()` из модуля `desktop_quick`).
//!
//! Точки подключения (оркестратор, `main.rs`):
//! - поле `desktop_settings: desktop_settings::State` в `ShellView`;
//! - `mod desktop_settings;` рядом с остальными `desktop_*`.
//! Перерегистрация сочетания при `save_settings`/`F5` здесь не делается:
//! это `desktop_quick_sync`, который оркестратор зовёт сам. Запись поэтому
//! только правит `config.quick.hotkey` и сохраняет; снятие нынешнего
//! сочетания на время захвата — тем же сохранением пустой строки.
//!
//! Правило захвата — как в egui (`crates/anvil/src/ui/settings.rs`,
//! `combo_of`): нужен Ctrl или Alt; с одним модификатором — только Пробел
//! и F1…F24, иначе сочетание отъедало бы клавиши у всех программ.
//! На неподдерживаемых ОС (`cfg!(windows)` ложно) поле отключено с
//! пояснением, а не показывает ложное состояние.

use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Button, Dot, FieldRow, Mono, Note, Tone};
use anvil_platform::hotkey::{self, Combo};
use gpui::prelude::*;

use super::{Context, Div, FocusHandle, KeyDownEvent, ShellView, Window, col, div, px};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние поля сочетания на экране настроек.
pub(super) struct State {
    /// Идёт захват следующего нажатия.
    recording: bool,
    /// Сочетание до захвата: возвращается при отмене.
    backup: Option<String>,
    /// Фокус строки захвата: клавиши приходят сюда пузырями.
    capture_focus: Option<FocusHandle>,
}

impl Default for State {
    fn default() -> Self {
        Self { recording: false, backup: None, capture_focus: None }
    }
}

/// Что экран говорит о сочетании: тон точки и текст — как в egui (`hotkey`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotkeyStatus {
    /// Зарегистрировано и работает.
    Free,
    /// Регистрация ещё идёт.
    Pending,
    /// Занято другой программой — ошибка, нужны другие клавиши.
    Busy,
    /// Сочетание не задано или не разбирается.
    Unset,
    /// ОС не поддерживает глобальные сочетания.
    Unsupported,
}

/// Классификация состояния регистрации для строки настроек. Неподдерживаемая
/// ОС важнее любого состояния потока (на Linux/macOS оно всегда `Invalid`).
fn hotkey_status(state: &hotkey::State, configured: bool, supported: bool) -> HotkeyStatus {
    if !supported {
        return HotkeyStatus::Unsupported;
    }
    match state {
        hotkey::State::Ready => HotkeyStatus::Free,
        hotkey::State::Pending if configured => HotkeyStatus::Pending,
        hotkey::State::Busy => HotkeyStatus::Busy,
        _ => HotkeyStatus::Unset,
    }
}

/// Имя клавиши GPUI (`KeyDownEvent.keystroke.key`) → имя для
/// [`Combo::parse`]: только Пробел, буквы, цифры и F1…F24.
fn combo_key_name(key: &str) -> Option<String> {
    let key = key.to_ascii_lowercase();
    if key == "space" {
        return Some("Space".to_owned());
    }
    if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(key.to_ascii_uppercase());
    }
    if let Some(number) = key.strip_prefix('f')
        && number.parse::<u32>().is_ok_and(|n| (1..=24).contains(&n))
    {
        return Some(format!("F{number}"));
    }
    None
}

/// Нажатая клавиша с модификаторами → сочетание (правило egui `combo_of`).
fn captured_combo(key: &str, ctrl: bool, alt: bool, shift: bool) -> Option<Combo> {
    if !(ctrl || alt) {
        return None;
    }
    let name = combo_key_name(key)?;
    let count = [ctrl, alt, shift].into_iter().filter(|&on| on).count();
    let free = name == "Space" || name.starts_with('F');
    if count < 2 && !free {
        return None;
    }
    let mut text = String::new();
    for (on, label) in [(ctrl, "Ctrl"), (alt, "Alt"), (shift, "Shift")] {
        if on {
            text.push_str(label);
            text.push('+');
        }
    }
    text.push_str(&name);
    Combo::parse(&text)
}

impl ShellView {
    /// Поле глобального сочетания с записью и строкой состояния регистрации
    /// (вкладка «Запуск», секция «Быстрый запуск»).
    pub(super) fn desktop_settings_hotkey_block(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let supported = cfg!(windows);
        if self.desktop_settings.recording {
            // Захват: строка сфокусирована, клавиши ловит `on_key_down` ниже,
            // а не кнопки и сочетания каркаса — они остановлены в обработчике.
            let focus = self.desktop_settings.capture_focus.get_or_insert_with(|| tab_stop_handle(cx)).clone();
            let row = FieldRow::new(palette, "shell-settings-row-hotkey", t("Сочетание клавиш")).child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(div().text_color(col(palette.accent_text)).child(t("Нажмите сочетание… · Esc — отмена")))
                    .child(
                        Button::ghost(palette, "shell-settings-hotkey-cancel", t("Отмена"))
                            .focus(self.focus_hotkey_change.clone())
                            .on_click(cx, |this, _window, cx| this.desktop_settings_cancel_capture(cx)),
                    ),
            );
            let capture =
                div().track_focus(&focus).on_key_down(cx.listener(Self::desktop_settings_capture_key)).child(row);
            return div().flex().flex_col().gap(px(sizes::GAP_Y)).child(capture).child(Note::decorative(
                palette,
                t("Нужен Ctrl или Alt и ещё один модификатор; с одним — только Пробел и F1…F24."),
            ));
        }
        let configured = Combo::parse(self.config.quick.hotkey.trim()).is_some();
        let combo = if configured {
            self.config.quick.hotkey.clone()
        } else {
            t("Сочетание не задано").to_owned()
        };
        let row = FieldRow::new(palette, "shell-settings-row-hotkey", t("Сочетание клавиш")).child(
            div().flex().flex_row().items_center().gap(px(sizes::GAP_X)).child(Mono::decorative(palette, combo)).child(
                Button::ghost(palette, "shell-settings-hotkey-change", t("Изменить…"))
                    .disabled(!editable || !supported)
                    .focus(self.focus_hotkey_change.clone())
                    .on_click(cx, |this, window, cx| this.desktop_settings_start_capture(window, cx)),
            ),
        );
        let status = hotkey_status(&self.desktop_hotkey_state(), configured, supported);
        let (tone, text, is_error) = match status {
            HotkeyStatus::Free => (Tone::Success, t("Свободно — работает из любой программы"), false),
            HotkeyStatus::Pending => (Tone::Success, t("Проверяю…"), false),
            HotkeyStatus::Busy => (Tone::Danger, t("Занято другой программой — выберите другое"), true),
            HotkeyStatus::Unset => (Tone::Danger, t("Сочетание не задано"), true),
            HotkeyStatus::Unsupported => {
                (Tone::Warning, t("Глобальное сочетание поддерживается только в Windows"), false)
            }
        };
        let status_line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(Dot::decorative(palette, tone))
            .child(div().text_color(col(if is_error { palette.text } else { palette.weak })).child(text));
        div().flex().flex_col().gap(px(sizes::GAP_Y)).child(row).child(status_line)
    }

    /// Начать запись: нынешнее сочетание снимается сохранением пустой строки
    /// (регистрацию обновит `desktop_quick_sync` оркестратора при
    /// `save_settings`), иначе его нажатие перехватит Windows, а не захват.
    fn desktop_settings_start_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() || self.desktop_settings.recording || !cfg!(windows) {
            return;
        }
        let backup = self.config.quick.hotkey.clone();
        self.config.quick.hotkey = String::new();
        if !self.save_settings(cx) {
            // `save_settings` сам вернул `config` к сохранённому; захват не начинаем.
            return;
        }
        self.desktop_settings.backup = Some(backup);
        self.desktop_settings.recording = true;
        let focus = self.desktop_settings.capture_focus.get_or_insert_with(|| tab_stop_handle(cx)).clone();
        focus.focus(window, cx);
        cx.notify();
    }

    /// Отменить запись (Esc или «Отмена»): прежнее сочетание — обратно.
    fn desktop_settings_cancel_capture(&mut self, cx: &mut Context<Self>) {
        if !self.desktop_settings.recording {
            return;
        }
        self.desktop_settings.recording = false;
        if let Some(old) = self.desktop_settings.backup.take() {
            self.config.quick.hotkey = old;
            let _ = self.save_settings(cx);
        }
        cx.notify();
    }

    /// Клавиши захвата: Esc без модификаторов — отмена; подходящее сочетание
    /// сохраняется, неподходящее просто ждёт следующего нажатия (как egui).
    /// Все клавиши на время захвата остановлены: они — сочетанию, а не
    /// кнопкам и сочетаниям каркаса.
    fn desktop_settings_capture_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.desktop_settings.recording {
            return;
        }
        cx.stop_propagation();
        window.prevent_default();
        if event.is_held {
            return;
        }
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;
        if (key == "escape" || key == "esc") && !mods.control && !mods.alt && !mods.shift {
            self.desktop_settings_cancel_capture(cx);
            return;
        }
        let Some(combo) = captured_combo(key, mods.control, mods.alt, mods.shift) else {
            return;
        };
        self.desktop_settings.recording = false;
        self.desktop_settings.backup = None;
        self.config.quick.hotkey = combo.keys().join("+");
        let _ = self.save_settings(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captured_follows_egui_rule() {
        // С одним модификатором — только Пробел и F1…F24.
        assert_eq!(captured_combo("space", true, false, false), Combo::parse("Ctrl+Space"));
        assert_eq!(captured_combo("f5", false, true, false), Combo::parse("Alt+F5"));
        assert_eq!(captured_combo("c", true, false, false), None);
        assert_eq!(captured_combo("k", false, false, true), None);
        // С двумя модификаторами — обычная клавиша.
        assert_eq!(captured_combo("c", true, false, true), Combo::parse("Ctrl+Shift+C"));
        assert_eq!(captured_combo("A", true, true, false), Combo::parse("Ctrl+Alt+A"));
        assert_eq!(captured_combo("7", true, true, false), Combo::parse("Ctrl+Alt+7"));
        assert_eq!(captured_combo("f24", false, true, true), Combo::parse("Alt+Shift+F24"));
        // Не-клавиши сочетаний не дают.
        assert_eq!(captured_combo("enter", true, true, false), None);
        assert_eq!(captured_combo("escape", true, true, false), None);
        assert_eq!(captured_combo("f25", true, true, false), None);
    }

    #[test]
    fn status_classification() {
        assert_eq!(hotkey_status(&hotkey::State::Ready, true, false), HotkeyStatus::Unsupported);
        assert_eq!(hotkey_status(&hotkey::State::Ready, true, true), HotkeyStatus::Free);
        assert_eq!(hotkey_status(&hotkey::State::Pending, true, true), HotkeyStatus::Pending);
        assert_eq!(hotkey_status(&hotkey::State::Pending, false, true), HotkeyStatus::Unset);
        assert_eq!(hotkey_status(&hotkey::State::Busy, true, true), HotkeyStatus::Busy);
        assert_eq!(hotkey_status(&hotkey::State::Invalid, false, true), HotkeyStatus::Unset);
    }
}
