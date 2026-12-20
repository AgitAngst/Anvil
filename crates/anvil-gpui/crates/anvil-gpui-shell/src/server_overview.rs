//! Вкладка «Обзор» вида «Серверы» GPUI (этап 8, `migrate-anvil-desktop`):
//! карточки установленных на выбранной машине экземпляров поверх общей
//! логики `anvil_core::servers` и данных последней проверки
//! (`anvil_core::machine::Seen` в записи машины). Шапку машины, список
//! машин, вкладки и «Ход работы» даёт каркас; здесь только тело обзора и
//! раздел «Серверы» для настроек Кузницы. Диалогов у модуля нет, поэтому
//! overlay/open здесь нет.
//!
//! Действия: кнопки службы идут единственным путём запуска каркаса
//! (`server_start`); «Обслуживание» и «Журнал» лишь выбирают экземпляр
//! (`server_pick`) и ставят вкладку (`server_tab`); «Обновить…» открывает
//! форму установки в режиме обновления через `server_install_begin`
//! каркаса. Всё рабочее — только при `can_edit()` и свободной машине.
//! Проверка машин здесь не запускается (в том числе в настройках), чтобы
//! показ экрана не ходил по SSH сам.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anvil_core::machine::{Machine, Seen};
use anvil_core::servers::{Job, Verb};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Badge, Button, Card, CardTitle, EmptyState, FieldRow, Mono, Note, SectionLabel, Switch, Tone};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Window, div, px};

use super::{ShellView, col};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Состояние экрана обзора: ручки фокуса кнопок карточек по ключу.
/// Живёт в `ShellView` полем `server_overview`.
#[derive(Default)]
pub(super) struct State {
    /// Ручки фокуса controls экрана по ключу: создаются один раз.
    dyn_focus: HashMap<String, FocusHandle>,
}

impl State {
    fn server_overview_focus(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }
}

/// Заголовок карточки экземпляра: имя манифеста (или `id` модуля, когда
/// манифеста в реестре нет) и, у экземпляра, его имя после точки.
fn server_overview_title(manifest_name: Option<&str>, seen: &Seen) -> String {
    let name = manifest_name.unwrap_or(seen.module.as_str());
    match seen.instance_name() {
        "" => name.to_owned(),
        instance => format!("{name} · {instance}"),
    }
}

/// Бейдж состояния экземпляра: тон и подпись, как в egui-обзоре.
fn server_overview_state(running: Option<bool>) -> (Tone, &'static str) {
    match running {
        Some(true) => (Tone::Success, t("Работает")),
        Some(false) => (Tone::Warning, t("Остановлен")),
        None => (Tone::Neutral, t("Состояние неизвестно")),
    }
}

/// Пояснение пустого обзора: ключ машины не подтверждён, машину ещё не
/// проверяли или известных серверов на ней не нашлось (тексты egui-обзора).
fn server_overview_empty_text(machine: &Machine) -> &'static str {
    if machine.fingerprint.is_empty() {
        t(
            "Ключ машины ещё не подтверждён. Нажмите «Проверить»: Anvil покажет отпечаток, и после вашего подтверждения подключится.",
        )
    } else if machine.checked == 0 {
        t("Машину ещё не проверяли. Нажмите «Проверить»: Anvil найдёт, какие серверы на ней стоят.")
    } else {
        t("Anvil не нашёл на этой машине известных серверов. Поставьте сервер кнопкой «Поставить сервер…».")
    }
}

/// Видимые экземпляры: скрытые модули — только при включённом
/// переключателе (правило — `servers.shown` каркасового состояния).
fn server_overview_visible(modules: &[Seen], shown: &dyn Fn(&Seen) -> bool) -> Vec<Seen> {
    modules.iter().filter(|seen| shown(seen)).cloned().collect()
}

/// Команды службы карточки: остановленному — запустить, иначе
/// перезапустить и остановить (как в egui-обзоре).
fn server_overview_verbs(running: Option<bool>) -> &'static [Verb] {
    match running {
        Some(false) => &[Verb::Start],
        _ => &[Verb::Restart, Verb::Stop],
    }
}

/// Папка манифестов: `modules/` в папке файла настроек (как
/// `anvil_core::servers::modules_dir` в egui-ядре).
fn server_overview_modules_dir(config_path: &Path) -> PathBuf {
    config_path.parent().unwrap_or(Path::new(".")).join(anvil_servers::registry::MODULES_DIR)
}

impl ShellView {
    /// Вкладка «Обзор»: карточки установленных экземпляров выбранной
    /// машины с данными последней проверки и переходами на обслуживание
    /// и в журнал. Машина занята или манифеста нет — рабочие кнопки
    /// карточки отключены, переходы по вкладкам остаются.
    pub(super) fn server_overview(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(machine) = self.server_machine() else {
            return div()
                .flex_1()
                .min_h(px(0.0))
                .child(
                    EmptyState::new(
                        palette,
                        "shell-server-overview-no-machine",
                        t("Машина не выбрана"),
                        Icon::Server,
                        t("Машина не выбрана"),
                    )
                    .text(t(
                        "Добавьте машину кнопкой «+» слева: Anvil подключится по SSH и покажет, какие серверы на ней стоят.",
                    )),
                );
        };
        let show_hidden = self.config.show_hidden_modules;
        let modules = server_overview_visible(&machine.modules, &|seen| self.servers.shown(&seen.module, show_hidden));
        let manifests: Vec<Option<anvil_servers::Manifest>> =
            modules.iter().map(|seen| self.server_manifest(&seen.module)).collect();
        let busy = self.servers.any_busy();
        let editable = self.can_edit();

        let mut body = div().w_full().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        if modules.is_empty() {
            body = body.child(
                EmptyState::new(
                    palette,
                    "shell-server-overview-empty",
                    t("Серверов нет"),
                    Icon::Server,
                    t("Серверов нет"),
                )
                .text(server_overview_empty_text(&machine)),
            );
            return body;
        }

        for (index, seen) in modules.iter().enumerate() {
            let manifest = &manifests[index];
            let known = manifest.is_some();
            let title = server_overview_title(manifest.as_ref().map(|m| m.name.as_str()), seen);
            let (tone, state_text) = server_overview_state(seen.running);

            let mut card =
                Card::at(palette, ElementId::named_usize("shell-server-overview-card", index), title.clone())
                    .child(CardTitle::decorative(palette, Icon::Server, title))
                    .child(div().h(px(sizes::GAP_Y)));

            let mut status = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
            status = status.child(Badge::decorative(palette, tone, state_text));
            if let Some(version) = &seen.version {
                status = status.child(Mono::decorative(palette, version.clone()).color(palette.weak));
            }
            status = status.child(Note::decorative(
                palette,
                format!("· {} {}", t("проверен"), anvil_core::i18n::ago(seen.checked)),
            ));
            card = card.child(status).child(div().h(px(sizes::GAP_Y)));

            if let Some(address) = &seen.address {
                card = card.child(
                    FieldRow::decorative(palette, t("Адрес"))
                        .child(Mono::decorative(palette, address.clone()).color(palette.text).truncate(true)),
                );
            }
            if let Some(fingerprint) = &seen.fingerprint {
                card = card.child(
                    FieldRow::decorative(palette, t("Отпечаток"))
                        .child(Mono::decorative(palette, fingerprint.clone()).color(palette.text).truncate(true)),
                );
            }
            for (key, value) in &seen.extra {
                let label = key.to_ascii_lowercase();
                let safe = if ["token", "password", "secret", "passphrase"].iter().any(|part| label.contains(part)) {
                    "…".to_owned()
                } else {
                    anvil_servers::redact::mask(value)
                };
                card = card.child(
                    FieldRow::decorative(palette, key.clone())
                        .child(Mono::decorative(palette, safe).color(palette.text).truncate(true)),
                );
            }
            card = card.child(div().h(px(sizes::GAP_Y)));

            // Действия карточки: служба — через запуск каркаса, переходы —
            // выбором экземпляра и вкладкой, обновление — формой каркаса.
            let mut actions = div().flex().flex_row().flex_wrap().items_center().gap(px(sizes::GAP_X));
            let machine_id = machine.id.clone();
            if known {
                for verb in server_overview_verbs(seen.running) {
                    let (verb_key, id_key, label) = match verb {
                        Verb::Start => ("start", "shell-server-overview-start", t("Запустить")),
                        Verb::Stop => ("stop", "shell-server-overview-stop", t("Остановить")),
                        Verb::Restart => ("restart", "shell-server-overview-restart", t("Перезапустить")),
                    };
                    let module = seen.module.clone();
                    let instance = seen.instance.clone();
                    let focus = self.server_overview.server_overview_focus(cx, &format!("service-{verb_key}-{index}"));
                    let machine_for_job = machine_id.clone();
                    let button = if *verb == Verb::Stop {
                        Button::ghost_at(palette, ElementId::named_usize(id_key, index), label)
                    } else {
                        Button::secondary_at(palette, ElementId::named_usize(id_key, index), label)
                    };
                    actions = actions.child(button.disabled(!editable || busy).focus(focus).on_click(
                        cx,
                        move |this, _window, cx| {
                            let _ = this.server_start(
                                &machine_for_job,
                                Job::Service { module: module.clone(), instance: instance.clone(), verb: *verb },
                                cx,
                            );
                        },
                    ));
                }
            }

            let module_for_tab = seen.module.clone();
            let instance_for_tab = seen.instance.clone();
            let maintenance_focus = self.server_overview.server_overview_focus(cx, &format!("maintenance-{index}"));
            actions = actions.child(
                Button::secondary_at(
                    palette,
                    ElementId::named_usize("shell-server-overview-maintenance", index),
                    t("Обслуживание"),
                )
                .focus(maintenance_focus)
                .on_click(cx, move |this, _window, cx| {
                    this.server_pick(module_for_tab.clone(), instance_for_tab.clone(), cx);
                    this.server_tab = 1;
                    cx.notify();
                }),
            );

            let module_for_journal = seen.module.clone();
            let instance_for_journal = seen.instance.clone();
            let journal_focus = self.server_overview.server_overview_focus(cx, &format!("journal-{index}"));
            actions = actions.child(
                Button::ghost_at(palette, ElementId::named_usize("shell-server-overview-journal", index), t("Журнал"))
                    .focus(journal_focus)
                    .on_click(cx, move |this, _window, cx| {
                        this.server_pick(module_for_journal.clone(), instance_for_journal.clone(), cx);
                        this.server_tab = 2;
                        cx.notify();
                    }),
            );

            let update_focus = self.server_overview.server_overview_focus(cx, &format!("update-{index}"));
            let machine_for_update = machine.clone();
            let seen_for_update = seen.clone();
            actions = actions.child(
                Button::secondary_at(
                    palette,
                    ElementId::named_usize("shell-server-overview-update", index),
                    t("Обновить…"),
                )
                .disabled(!editable || busy || !known)
                .focus(update_focus)
                .on_click(cx, move |this, window, cx| {
                    this.server_install_begin(machine_for_update.clone(), Some(seen_for_update.clone()), window, cx);
                }),
            );
            card = card.child(actions);

            if !known {
                card = card.child(div().h(px(sizes::GAP_Y))).child(Note::decorative(
                    palette,
                    t("Манифеста этого сервера нет в папке modules: управлять им из Anvil нельзя."),
                ));
            }
            body = body.child(card);
        }
        body
    }

    /// Раздел «Серверы» для настроек Кузницы: переключатель скрытых
    /// модулей (конфиг, откат при отказе записи), папка манифестов,
    /// загруженный реестр и не принятые манифесты с причиной. Проверку
    /// машин не запускает: автопроверки при показе нет.
    pub(super) fn server_settings(&mut self, palette: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let show_hidden = self.config.show_hidden_modules;
        let loaded: Vec<(String, String, bool)> = self
            .servers
            .registry
            .modules(show_hidden)
            .map(|m| (m.manifest.id.clone(), m.manifest.name.clone(), m.manifest.hidden))
            .collect();
        let broken: Vec<(String, String)> =
            self.servers.registry.broken(show_hidden).map(|b| (b.origin.label(), b.reason.clone())).collect();
        let folder = self.working_path().map(|path| server_overview_modules_dir(&path));

        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        body = body.child(SectionLabel::decorative(palette, t("Серверы")));

        let hidden_focus = self.server_overview.server_overview_focus(cx, "settings-hidden");
        body = body.child(
            Switch::new(palette, "shell-server-settings-hidden", t("Скрытые модули"), show_hidden)
                .disabled(!editable)
                .focus(hidden_focus)
                .on_click(cx, move |this, _window, cx| {
                    if !this.can_edit() {
                        return;
                    }
                    let old = this.config.show_hidden_modules;
                    this.config.show_hidden_modules = !old;
                    if !this.save_settings(cx) {
                        this.config.show_hidden_modules = old;
                    }
                    cx.notify();
                }),
        );
        body = body.child(Note::decorative(
            palette,
            t("Модули с hidden = true в манифесте видны в «Серверы» только при включённом переключателе."),
        ));

        if let Some(folder) = &folder {
            let blocked = !editable || self.servers.any_busy();
            let folder_path = folder.clone();
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(sizes::GAP_X))
                    .child(
                        Button::secondary(palette, "server-open-dir", t("Открыть папку"))
                            .disabled(blocked)
                            .focus(self.server_overview.server_overview_focus(cx, "open-dir"))
                            .on_click(cx, move |this, _, cx| {
                                if !this.can_edit() {
                                    return;
                                }
                                if let Err(error) = std::fs::create_dir_all(&folder_path)
                                    .map_err(|e| e.to_string())
                                    .and_then(|()| anvil_platform::open_folder(&folder_path))
                                {
                                    this.push_toast(error, Tone::Danger, cx);
                                }
                            }),
                    )
                    .child(
                        Button::secondary(palette, "server-reload", t("Перечитать"))
                            .disabled(blocked)
                            .focus(self.server_overview.server_overview_focus(cx, "reload"))
                            .on_click(cx, |this, _, cx| {
                                if this.can_edit()
                                    && !this.servers.any_busy()
                                    && let Some(path) = this.working_path()
                                {
                                    this.servers.reload(&path);
                                    cx.notify();
                                }
                            }),
                    ),
            );
            body = body.child(Note::decorative(palette, t("Манифесты модулей — файлы .toml в папке:")));
            body =
                body.child(Mono::decorative(palette, folder.display().to_string()).color(palette.text).truncate(true));
        }
        body = body.child(Note::decorative(palette, format!("{} {}", t("Загружено модулей:"), loaded.len())));
        for (id, name, hidden) in &loaded {
            let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
            row = row.child(div().child(name.clone())).child(Mono::decorative(palette, id.clone()).color(palette.weak));
            if *hidden {
                row = row.child(Mono::decorative(palette, "hidden = true").color(palette.weak));
            }
            body = body.child(row);
        }

        if !broken.is_empty() {
            body = body.child(Note::decorative(palette, t("Не приняты — причина указана справа:")));
            for (file, reason) in &broken {
                let mut row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                row = row
                    .child(Icon::Warning.element(px(16.0), col(palette.warning)))
                    .child(Mono::decorative(palette, file.clone()).color(palette.text))
                    .child(div().flex_1().min_w(px(0.0)).child(Note::decorative(palette, reason.clone())));
                body = body.child(row);
            }
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(module: &str, instance: Option<&str>, running: Option<bool>) -> Seen {
        Seen { module: module.to_owned(), instance: instance.map(str::to_owned), running, ..Seen::default() }
    }

    #[test]
    fn title_uses_manifest_name_and_instance() {
        assert_eq!(server_overview_title(Some("Пример"), &seen("example", None, None)), "Пример");
        assert_eq!(server_overview_title(Some("Пример"), &seen("example", Some("two"), None)), "Пример · two");
        // Манифеста нет — заголовок по id модуля, экземпляр не теряется.
        assert_eq!(server_overview_title(None, &seen("example", Some("two"), None)), "example · two");
        assert_eq!(server_overview_title(None, &seen("example", None, None)), "example");
    }

    #[test]
    fn state_tone_follows_running() {
        assert_eq!(server_overview_state(Some(true)).0, Tone::Success);
        assert_eq!(server_overview_state(Some(false)).0, Tone::Warning);
        assert_eq!(server_overview_state(None).0, Tone::Neutral);
        // Подписи трёх состояний различны в любом языке.
        let texts =
            [server_overview_state(Some(true)).1, server_overview_state(Some(false)).1, server_overview_state(None).1];
        assert!(texts[0] != texts[1] && texts[1] != texts[2] && texts[0] != texts[2]);
    }

    #[test]
    fn empty_text_follows_machine_history() {
        let mut machine = Machine::default();
        let untrusted = server_overview_empty_text(&machine);
        machine.fingerprint = "SHA256:demo".into();
        let unchecked = server_overview_empty_text(&machine);
        machine.checked = 1;
        let checked = server_overview_empty_text(&machine);
        assert_eq!(
            untrusted,
            t(
                "Ключ машины ещё не подтверждён. Нажмите «Проверить»: Anvil покажет отпечаток, и после вашего подтверждения подключится."
            )
        );
        assert_eq!(
            unchecked,
            t("Машину ещё не проверяли. Нажмите «Проверить»: Anvil найдёт, какие серверы на ней стоят.")
        );
        assert_eq!(
            checked,
            t("Anvil не нашёл на этой машине известных серверов. Поставьте сервер кнопкой «Поставить сервер…».")
        );
    }

    #[test]
    fn visible_filters_hidden_modules() {
        // Подмена правила `servers.shown`: id «ghost» скрыт.
        let modules = vec![seen("example", None, None), seen("ghost", None, None), seen("example", Some("two"), None)];
        let shown = server_overview_visible(&modules, &|s| s.module != "ghost");
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[1].instance_name(), "two");
        let all = server_overview_visible(&modules, &|_| true);
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn verbs_follow_running_state() {
        assert_eq!(server_overview_verbs(Some(false)), &[Verb::Start]);
        assert_eq!(server_overview_verbs(Some(true)), &[Verb::Restart, Verb::Stop]);
        assert_eq!(server_overview_verbs(None), &[Verb::Restart, Verb::Stop]);
    }

    #[test]
    fn modules_dir_is_next_to_the_config_file() {
        let dir = server_overview_modules_dir(Path::new("cfg").join("anvil.toml").as_path());
        assert_eq!(dir, Path::new("cfg").join(anvil_servers::registry::MODULES_DIR));
        let bare = server_overview_modules_dir(Path::new("anvil.toml"));
        assert_eq!(bare, Path::new(anvil_servers::registry::MODULES_DIR));
    }
}
