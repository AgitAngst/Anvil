//! До переключения упаковки узнаём о выпусках Anvil, но не ставим egui поверх GPUI.
use super::*;
use anvil_core::i18n::t;
use anvil_update::{Config as UpdateConfig, State as Phase, Updater};

const VERSION: &str = env!("ANVIL_APP_VERSION");

#[derive(Default)]
pub(super) struct State {
    updater: Option<Updater>,
    settings: Option<(bool, bool, Option<String>)>,
    listener: Option<Task<()>>,
    focus: Option<FocusHandle>,
}

fn config() -> UpdateConfig {
    UpdateConfig::new("anvil-gpui-shell", VERSION, "AgitAngst/Anvil")
}

fn check(updater: &Updater, common: &anvil_core::config::CommonSettings, manual: bool) {
    if manual || common.check_updates {
        updater.check(common.prerelease, common.skip_version.as_deref(), manual);
    }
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
        let Some(updater) = &self.desktop_update.updater else { return panel };
        let phase = updater.state();
        let busy = matches!(phase, Phase::Checking | Phase::Downloading { .. });
        let text = match phase {
            Phase::Idle => String::new(),
            Phase::Checking => t("Проверяю выпуски Anvil…").to_owned(),
            Phase::UpToDate => t("Новых выпусков Anvil нет.").to_owned(),
            Phase::Failed { error, .. } => error,
            Phase::Available(update) | Phase::Downloading { update, .. } | Phase::Ready { update, .. } => {
                format!("Anvil {} · {}", update.version, t("Установка штатной версии поверх GPUI отключена."))
            }
        };
        let focus = self.desktop_update.focus.get_or_insert_with(|| tab_stop_handle(cx)).clone();
        panel = panel.child(
            Button::secondary(p, "shell-update-check", t("Проверить обновления Anvil"))
                .disabled(!self.can_edit() || busy)
                .focus(focus)
                .on_click(cx, |this, _, _| {
                    if this.can_edit()
                        && let Some(updater) = &this.desktop_update.updater
                    {
                        check(updater, &this.config.common, true);
                    }
                }),
        );
        if !text.is_empty() {
            panel = panel.child(Note::decorative(p, text));
        }
        panel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::Duration;

    #[test]
    fn local_release_check_does_not_select_the_egui_archive() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut cfg = config();
        cfg.api = format!("http://{}", listener.local_addr().unwrap());
        cfg.web = cfg.api.clone();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
            for line in BufReader::new(&stream).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let body = r#"[{"tag_name":"v9.9.9","html_url":"https://example.invalid","draft":false,"prerelease":false,"assets":[{"name":"anvil-9.9.9-windows-x64.zip","size":1,"browser_download_url":"https://example.invalid/app"}]}]"#;
            write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len())
                .unwrap();
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let updater = Updater::with_repaint(cfg, move || {
            let _ = tx.send(());
        });
        let mut settings = Config::default().common;
        settings.check_updates = false;
        check(&updater, &settings, false);
        assert_eq!(updater.state(), Phase::Idle);
        settings.check_updates = true;
        check(&updater, &settings, false);
        while matches!(updater.state(), Phase::Checking) {
            rx.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        let Phase::Available(update) = updater.state() else {
            panic!("unexpected update state: {:?}", updater.state())
        };
        assert!(update.asset.is_none());
        server.join().unwrap();
    }
}
