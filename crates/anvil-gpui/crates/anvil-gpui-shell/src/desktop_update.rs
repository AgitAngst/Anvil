//! Штатное обновление Anvil после одобрения GPUI: GPUI собирается штатным `anvil.exe`
//! (резервный egui — `anvil-egui.exe` рядом, его обновление не трогает), поэтому ищется
//! архив `anvil-<версия>-windows-x64.zip`, а установка — штатная реализация `anvil-update`.
//! Скачивание и установка не начинаются сами: сначала кнопка в панели, затем отдельное
//! подтверждение; установленные файлы запускаются только явным перезапуском.
use super::*;
use anvil_core::i18n::t;
use anvil_gpui::Progress;
use anvil_update::{Config as UpdateConfig, State as Phase, Updater};

const VERSION: &str = env!("ANVIL_APP_VERSION");

#[derive(Default)]
pub(super) struct State {
    updater: Option<Updater>,
    settings: Option<(bool, bool, Option<String>)>,
    listener: Option<Task<()>>,
    /// Версия, для которой нажата первая кнопка и ждётся подтверждение установки.
    confirm_for: Option<String>,
    /// Ошибка явного перезапуска: после неё окно не закрывается, текст виден в панели.
    restart_error: Option<String>,
    focus_check: Option<FocusHandle>,
    focus_install: Option<FocusHandle>,
    focus_confirm: Option<FocusHandle>,
    focus_cancel: Option<FocusHandle>,
    focus_retry: Option<FocusHandle>,
    focus_restart: Option<FocusHandle>,
    focus_page: Option<FocusHandle>,
}

fn config() -> UpdateConfig {
    // Имя приложения задаёт архив: `anvil` → `anvil-<версия>-windows-x64.zip`.
    UpdateConfig::new("anvil", VERSION, "AgitAngst/Anvil")
}

fn check(updater: &Updater, common: &anvil_core::config::CommonSettings, manual: bool) {
    if manual || common.check_updates {
        updater.check(common.prerelease, common.skip_version.as_deref(), manual);
    }
}

/// Версия, которую можно ставить по подтверждению: доступная или та, чья установка уже
/// пробовалась и упала (повтор — после того же подтверждения). Иначе ставить нечего.
fn target_version(phase: &Phase) -> Option<String> {
    match phase {
        Phase::Available(update) | Phase::Failed { update: Some(update), .. } => Some(update.version.to_string()),
        _ => None,
    }
}

/// Первая кнопка («Скачать и установить» / «Повторить»): только вооружает подтверждение
/// под конкретную версию, сама ничего не скачивает.
fn arm_install(state: &mut State, phase: &Phase) -> bool {
    match target_version(phase) {
        Some(version) => {
            state.confirm_for = Some(version);
            true
        }
        None => false,
    }
}

/// Подтверждение: срабатывает один раз и только для той версии, под которую взводилось
/// (устаревшее подтверждение под другую версию сбрасывается, а не ставится молча).
fn take_confirmed(state: &mut State, phase: &Phase) -> bool {
    let taken = state.confirm_for.is_some() && state.confirm_for == target_version(phase);
    state.confirm_for = None;
    taken
}

fn cancel_install(state: &mut State) {
    state.confirm_for = None;
}

/// Явный перезапуск в новую версию. `anvil-update` помечает `restarting` только после
/// успешного запуска; вызывающий закрывает окно лишь при `Ok` и только тогда.
fn restart_now(updater: &Updater) -> Result<(), String> {
    updater.restart()
}

fn fraction(done: u64, total: u64) -> Option<f32> {
    (total > 0).then(|| (done as f32 / total as f32).clamp(0.0, 1.0))
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / 1_048_576.0
}

fn has_files(asset: &Option<anvil_update::Asset>, sums: &Option<anvil_update::Asset>) -> bool {
    asset.is_some() && sums.is_some()
}

impl ShellView {
    pub(super) fn desktop_update_init(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() || self.desktop_update.updater.is_some() {
            return;
        }
        let (tx, rx) = async_channel::bounded(1);
        self.desktop_update.updater = Some(Updater::with_repaint(config(), move || {
            let _ = tx.try_send(());
        }));
        self.desktop_update.listener = Some(cx.spawn(async move |this, cx| {
            while rx.recv().await.is_ok() {
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));
        self.desktop_update_sync(cx);
    }

    pub(super) fn desktop_update_sync(&mut self, _cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let Some(updater) = &self.desktop_update.updater else { return };
        let common = &self.config.common;
        let settings = (common.check_updates, common.prerelease, common.skip_version.clone());
        if self.desktop_update.settings.as_ref() != Some(&settings) {
            self.desktop_update.settings = Some(settings);
            check(updater, common, false);
        }
    }

    pub(super) fn desktop_update_panel(&mut self, p: Palette, _window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut panel = div().flex().flex_col().gap(px(sizes::GAP_Y));
        let Some(updater) = self.desktop_update.updater.clone() else { return panel };
        let editable = self.can_edit();
        let ru = self.lang() == GpuiLang::Ru;
        let phase = updater.state();
        let busy = matches!(phase, Phase::Checking | Phase::Downloading { .. } | Phase::Ready { .. });

        // Строка состояния и ход; действия по фазе — ниже, после кнопки проверки.
        let mut progress: Option<f32> = None;
        let text = match &phase {
            Phase::Idle => String::new(),
            Phase::Checking => t("Проверяю выпуски Anvil…").to_owned(),
            Phase::UpToDate => t("Новых выпусков Anvil нет.").to_owned(),
            Phase::Available(update) => {
                if has_files(&update.asset, &update.sums) {
                    format!("Anvil {} · {}", update.version, t("Доступна новая версия Anvil."))
                } else {
                    format!(
                        "Anvil {} · {}",
                        update.version,
                        t("В выпуске нет архива для этой системы или SHA256SUMS.")
                    )
                }
            }
            Phase::Downloading { update, done, total } => {
                progress = fraction(*done, *total);
                format!(
                    "{} Anvil {} · {:.1} / {:.1} {}",
                    t("Скачиваю"),
                    update.version,
                    mb(*done),
                    mb(*total),
                    t("МБ")
                )
            }
            Phase::Ready { update, .. } => {
                format!(
                    "Anvil {} · {}",
                    update.version,
                    t("Обновление установлено. Перезапустите программу, чтобы перейти на новую версию.")
                )
            }
            Phase::Failed { update: Some(update), error } => {
                format!(
                    "Anvil {} · {}: {}",
                    update.version,
                    t("Обновление не удалось"),
                    anvil_update::errors::describe(error, ru)
                )
            }
            Phase::Failed { update: None, error } => {
                format!("{}: {}", t("Проверка не удалась"), anvil_update::errors::describe(error, ru))
            }
        };
        let target = target_version(&phase);
        let installable = match &phase {
            Phase::Available(update)
            | Phase::Failed {
                update: Some(update),
                ..
            } => has_files(&update.asset, &update.sums),
            _ => false,
        };
        let armed = match (&self.desktop_update.confirm_for, &target) {
            (Some(armed), Some(now)) => armed == now,
            _ => false,
        };
        let page = match &phase {
            Phase::Available(update)
            | Phase::Failed {
                update: Some(update),
                ..
            } => Some(update.page.clone()),
            _ => None,
        };

        panel = panel.child(
            Button::secondary(p, "shell-update-check", t("Проверить обновления Anvil"))
                .disabled(!editable || busy)
                .focus(self.desktop_update.focus_check.get_or_insert_with(|| tab_stop_handle(cx)).clone())
                .on_click(cx, |this, _, _| {
                    if !this.can_edit() {
                        return;
                    }
                    let Some(updater) = this.desktop_update.updater.clone() else { return };
                    this.desktop_update.confirm_for = None;
                    this.desktop_update.restart_error = None;
                    check(&updater, &this.config.common, true);
                }),
        );
        if !text.is_empty() {
            panel = panel.child(Note::decorative(p, text));
        }

        match &phase {
            Phase::Downloading { .. } => {
                panel = panel.child(Progress::new(p, "shell-update-progress", t("Скачиваю"), progress));
            }
            Phase::Available(_) | Phase::Failed { update: Some(_), .. } if installable => {
                if armed {
                    panel = panel.child(Note::decorative(
                        p,
                        t("Скачать и установить новую версию поверх текущей?"),
                    ));
                    let row = div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_wrap()
                        .gap(px(sizes::GAP_X))
                        .child(
                            Button::primary(p, "shell-update-install-confirm", t("Установить"))
                                .disabled(!editable)
                                .focus(
                                    self.desktop_update
                                        .focus_confirm
                                        .get_or_insert_with(|| tab_stop_handle(cx))
                                        .clone(),
                                )
                                .on_click(cx, |this, _, cx| {
                                    if !this.can_edit() {
                                        return;
                                    }
                                    let Some(updater) = this.desktop_update.updater.clone() else { return };
                                    if take_confirmed(&mut this.desktop_update, &updater.state()) {
                                        updater.install();
                                    }
                                    cx.notify();
                                }),
                        )
                        .child(
                            Button::ghost(p, "shell-update-install-cancel", t("Отмена"))
                                .focus(
                                    self.desktop_update
                                        .focus_cancel
                                        .get_or_insert_with(|| tab_stop_handle(cx))
                                        .clone(),
                                )
                                .on_click(cx, |this, _, cx| {
                                    cancel_install(&mut this.desktop_update);
                                    cx.notify();
                                }),
                        );
                    panel = panel.child(row);
                } else if matches!(phase, Phase::Available(_)) {
                    panel = panel.child(
                        Button::primary(p, "shell-update-install", t("Скачать и установить"))
                            .disabled(!editable)
                            .focus(
                                self.desktop_update
                                    .focus_install
                                    .get_or_insert_with(|| tab_stop_handle(cx))
                                    .clone(),
                            )
                            .on_click(cx, |this, _, cx| {
                                if !this.can_edit() {
                                    return;
                                }
                                let Some(updater) = this.desktop_update.updater.clone() else { return };
                                if arm_install(&mut this.desktop_update, &updater.state()) {
                                    cx.notify();
                                }
                            }),
                    );
                } else {
                    panel = panel.child(
                        Button::secondary(p, "shell-update-retry", t("Повторить"))
                            .disabled(!editable)
                            .focus(
                                self.desktop_update
                                    .focus_retry
                                    .get_or_insert_with(|| tab_stop_handle(cx))
                                    .clone(),
                            )
                            .on_click(cx, |this, _, cx| {
                                if !this.can_edit() {
                                    return;
                                }
                                let Some(updater) = this.desktop_update.updater.clone() else { return };
                                if arm_install(&mut this.desktop_update, &updater.state()) {
                                    cx.notify();
                                }
                            }),
                    );
                }
            }
            Phase::Available(_) | Phase::Failed { update: Some(_), .. } if page.is_some() => {
                let page = page.clone().unwrap_or_default();
                panel = panel.child(
                    Button::ghost(p, "shell-update-page", t("Страница на GitHub"))
                        .disabled(!editable)
                        .focus(self.desktop_update.focus_page.get_or_insert_with(|| tab_stop_handle(cx)).clone())
                        .on_click(cx, move |_this, _window, cx| cx.open_url(&page)),
                );
            }
            Phase::Ready { .. } => {
                panel = panel.child(
                    Button::primary(p, "shell-update-restart", t("Перезапустить"))
                        .disabled(!editable)
                        .focus(
                            self.desktop_update
                                .focus_restart
                                .get_or_insert_with(|| tab_stop_handle(cx))
                                .clone(),
                        )
                        .on_click(cx, |this, window, cx| {
                            if !this.can_edit() {
                                return;
                            }
                            let Some(updater) = this.desktop_update.updater.clone() else { return };
                            this.desktop_update.restart_error = None;
                            match restart_now(&updater) {
                                // Новая версия запущена (`restarting` внутри): закрываемся
                                // по-настоящему через `desktop_exit`, а не прячемся в трей.
                                Ok(()) => this.desktop_exit(window, cx),
                                Err(error) => {
                                    this.desktop_update.restart_error =
                                        Some(format!("{}: {error}", t("Не удалось перезапуститься")));
                                    cx.notify();
                                }
                            }
                        }),
                );
                if let Some(error) = &self.desktop_update.restart_error {
                    panel = panel.child(Note::decorative(p, error.clone()));
                }
            }
            _ => {}
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_update::{Asset, Update, Version};
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    /// Крошечный HTTP-сервер на один запрос: заголовки читает до пустой строки,
    /// отвечает тем, что соберёт `response` по адресу сервера.
    fn serve_once(
        response: impl FnOnce(&str) -> String + Send + 'static,
    ) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let body = response(&base);
            write!(stream, "{body}").unwrap();
        });
        (base, server)
    }

    fn release_response(base: &str) -> String {
        let body = format!(
            r#"[{{"tag_name":"v9.9.9","html_url":"{base}/releases/tag/v9.9.9","draft":false,"prerelease":false,"assets":[{{"name":"anvil-egui-9.9.9-windows-x64.zip","size":1,"browser_download_url":"{base}/files/anvil-egui-9.9.9-windows-x64.zip"}},{{"name":"anvil-gpui-shell-9.9.9-windows-x64.zip","size":1,"browser_download_url":"{base}/files/anvil-gpui-shell-9.9.9-windows-x64.zip"}},{{"name":"anvil-9.9.9-windows-x64.zip","size":123,"browser_download_url":"{base}/files/anvil-9.9.9-windows-x64.zip"}},{{"name":"SHA256SUMS","size":10,"browser_download_url":"{base}/files/SHA256SUMS"}}]}}]"#
        );
        format!(
            "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    fn updater_at(base: &str) -> (Updater, std::sync::mpsc::Receiver<()>) {
        let mut cfg = config();
        cfg.api = base.to_owned();
        cfg.web = base.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        (Updater::with_repaint(cfg, move || {
            let _ = tx.send(());
        }), rx)
    }

    fn wait_checked(updater: &Updater, rx: &std::sync::mpsc::Receiver<()>) {
        while matches!(updater.state(), Phase::Checking) {
            rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }
    }

    fn fake_update(text: &str) -> Update {
        let version = Version::parse(text).unwrap();
        let asset = Asset {
            name: format!("anvil-{version}-windows-x64.zip"),
            url: "http://127.0.0.1/files/a.zip".to_owned(),
            size: 1,
        };
        Update {
            version,
            tag: format!("v{text}"),
            notes: String::new(),
            page: "http://127.0.0.1/releases/tag/v1".to_owned(),
            asset: Some(asset.clone()),
            sums: Some(Asset { name: "SHA256SUMS".to_owned(), url: asset.url.clone(), size: 1 }),
        }
    }

    #[test]
    fn local_check_selects_the_standard_anvil_archive() {
        assert_eq!(config().app, "anvil", "архив ищется по штатному имени, не по gpui-shell");
        let (base, server) = serve_once(release_response);
        let (updater, rx) = updater_at(&base);
        let mut settings = Config::default().common;
        settings.check_updates = false;
        check(&updater, &settings, false);
        assert_eq!(updater.state(), Phase::Idle, "без настройки и без ручной проверки сети нет");
        check(&updater, &settings, true);
        wait_checked(&updater, &rx);
        let Phase::Available(update) = updater.state() else {
            panic!("unexpected update state: {:?}", updater.state())
        };
        let asset = update.asset.expect("штатный архив выпуска найден");
        assert_eq!(asset.name, "anvil-9.9.9-windows-x64.zip");
        assert_eq!(asset.url, format!("{base}/files/anvil-9.9.9-windows-x64.zip"));
        assert_eq!(update.sums.expect("SHA256SUMS найден").name, "SHA256SUMS");
        server.join().unwrap();
    }

    #[test]
    fn local_http_error_becomes_failed_without_an_update() {
        let (base, server) = serve_once(|_| {
            "HTTP/1.1 500 Internal Server Error\r\nConnection: close\r\nContent-Length: 0\r\n\r\n".to_owned()
        });
        let (updater, rx) = updater_at(&base);
        let settings = Config::default().common;
        check(&updater, &settings, true);
        wait_checked(&updater, &rx);
        let Phase::Failed { update, error } = updater.state() else {
            panic!("unexpected update state: {:?}", updater.state())
        };
        assert!(update.is_none());
        assert!(error.contains("500"), "{error}");
        server.join().unwrap();
    }

    #[test]
    fn install_confirmation_is_per_version_and_one_shot() {
        let update9 = fake_update("9.9.9");
        let available9 = Phase::Available(update9.clone());
        let available10 = Phase::Available(fake_update("10.0.0"));
        let mut state = State::default();

        assert!(!take_confirmed(&mut state, &available9), "без первой кнопки ничего не ставится");
        assert!(arm_install(&mut state, &available9));
        assert!(!take_confirmed(&mut state, &available10), "подтверждение чужой версии не срабатывает");
        assert!(state.confirm_for.is_none(), "устаревшее подтверждение сброшено");

        assert!(arm_install(&mut state, &available9));
        cancel_install(&mut state);
        assert!(!take_confirmed(&mut state, &available9), "отмена снимает подтверждение");

        assert!(arm_install(&mut state, &available9));
        assert!(take_confirmed(&mut state, &available9));
        assert!(!take_confirmed(&mut state, &available9), "второй раз то же подтверждение не срабатывает");

        let failed = Phase::Failed { update: Some(update9), error: "boom".to_owned() };
        assert!(arm_install(&mut state, &failed), "повтор после сбоя — через то же подтверждение");
        assert!(!arm_install(&mut state, &Phase::Idle));
        assert!(!arm_install(&mut state, &Phase::UpToDate));
    }

    #[test]
    fn restart_without_a_ready_update_fails_without_marking_restarting() {
        let updater = Updater::with_repaint(UpdateConfig::new("anvil", "0.1.0", "o/r"), || {});
        assert!(restart_now(&updater).is_err());
        assert!(!updater.restarting(), "окно закрывать нельзя: новая версия не запущена");
    }

    #[test]
    fn download_fraction_and_size_text() {
        assert_eq!(fraction(0, 0), None);
        assert_eq!(fraction(0, 100), Some(0.0));
        assert_eq!(fraction(50, 100), Some(0.5));
        assert_eq!(fraction(150, 100), Some(1.0), "больше целого — не бывает");
        assert_eq!(mb(1_572_864), 1.5);
    }
}
