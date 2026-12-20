//! Рабочая сессия существует только у владельца файла.
use super::{Cli, Config, Context, Path, PathBuf, Profile, ShellView, Task, Tone, Window};
use anvil_core::{Lang, ThemeChoice, profile};

pub(super) struct Events(async_channel::Receiver<()>, bool);

impl Events {
    pub(super) fn fresh(&self) -> bool {
        self.1
    }
    pub(super) fn claim(path: &Path) -> Result<Option<Self>, String> {
        if !cfg!(windows) {
            return Err("working profiles require Windows".into());
        }
        let claim = profile::claim_anvil_profile(path)?;
        if claim == anvil_platform::InstanceClaim::Taken {
            return Ok(None);
        }
        // Одного ожидающего запроса на активацию достаточно.
        let (tx, rx) = async_channel::bounded(1);
        profile::listen_anvil_profile(path, move || {
            !tx.is_closed() && {
                let _ = tx.try_send(());
                true
            }
        });
        Ok(Some(Self(rx, claim == anvil_platform::InstanceClaim::Fresh)))
    }
}

pub(super) struct Working {
    path: PathBuf,
    profile: Profile,
    pub(super) theme_override: Option<ThemeChoice>,
    pub(super) language_override: Option<Lang>,
    _activation: Task<()>,
}

impl Working {
    /// Папка кешей рядом с файлом настроек (`cache\` — как у egui-оболочки):
    /// кеш runs, база RustSec и прочее, что экраны держат вне настроек.
    pub(super) fn cache_dir(&self) -> PathBuf {
        self.path.with_file_name("cache")
    }

    fn display_config(&self) -> Config {
        let mut config = self.profile.config().clone();
        if let Some(theme) = self.theme_override {
            config.common.theme = theme;
        }
        if let Some(lang) = self.language_override {
            config.common.language = lang;
        }
        config
    }
}

impl ShellView {
    pub(super) fn working_path(&self) -> Option<PathBuf> {
        self.working.as_ref().map(|work| work.path.clone())
    }

    pub(super) fn attach_working(
        &mut self,
        profile: Profile,
        events: Events,
        cli: &Cli,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let super::Mode::Working(path) = &cli.mode else { unreachable!() };
        let activation = cx.spawn_in(window, async move |this, cx| {
            while events.0.recv().await.is_ok() {
                if this.update_in(cx, |view, window, cx| view.desktop_show(window, cx)).is_err() {
                    break;
                }
            }
        });
        self.working = Some(Working {
            path: path.clone(),
            profile,
            theme_override: cli.theme,
            language_override: cli.language,
            _activation: activation,
        });
        if self.load_error.is_none() {
            self.start_activity(path, cx);
            self.scan_working(cx);
        }
    }

    pub(super) fn can_edit(&self) -> bool {
        self.working.as_ref().is_some_and(|w| w.profile.can_edit())
    }

    pub(super) fn save_settings(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(work) = &mut self.working else { return false };
        let mut next = self.config.clone();
        // Параметры оформления командной строки действуют только до выхода.
        if work.theme_override.is_some() {
            next.common.theme = work.profile.config().common.theme;
        }
        if work.language_override.is_some() {
            next.common.language = work.profile.config().common.language;
        }
        if let Err(error) = work.profile.save(&next) {
            self.config = work.display_config();
            self.load_error = work.profile.error().map(str::to_owned);
            self.desktop_sync(cx);
            self.push_toast(format!("{}: {error}", anvil_core::i18n::t("Настройки не сохранены")), Tone::Danger, cx);
            return false;
        }
        anvil_core::runs::set_force_after(self.config.runs.force_after);
        self.desktop_sync(cx);
        cx.notify();
        true
    }

    pub(super) fn reload_working(&mut self, cx: &mut Context<Self>) {
        self.desktop_settings.recording = false;
        let Some(work) = &mut self.working else { return };
        work.profile = Profile::load(work.path.clone());
        self.load_error = work.profile.error().map(str::to_owned);
        if let Some(error) = &self.load_error {
            self.refresh_task = None;
            self.push_toast(
                format!("{}: {error}", anvil_core::i18n::t("Не удалось прочитать настройки")),
                Tone::Danger,
                cx,
            );
            self.desktop_sync(cx);
            return;
        }
        self.config = work.display_config();
        let path = work.path.clone();
        self.desktop_sync(cx);
        self.server_load();
        self.start_activity(&path, cx);
        self.settings_alias_fields.clear();
        self.settings_alias_texts.borrow_mut().clear();
        self.sync_appearance = true;
        self.scan_working(cx);
        cx.notify();
    }

    fn desktop_sync(&mut self, cx: &mut Context<Self>) {
        self.desktop_tray_sync(cx);
        self.desktop_quick_sync(cx);
        self.desktop_notify_sync(cx);
        self.desktop_update_sync(cx);
    }

    fn scan_working(&mut self, cx: &mut Context<Self>) {
        let config = self.config.clone();
        // Замена задачи отменяет доставку устаревшего снимка. Изменения
        // настроек во время обхода не затираются результатом сканирования.
        let scan = cx.background_executor().spawn(async move { anvil_core::source::inputs_with_targets(&config) });
        self.refresh_task = Some(cx.spawn(async move |this, cx| {
            let (inputs, targets) = scan.await;
            let _ = this.update(cx, |this, cx| {
                this.refresh_task = None;
                this.inputs = inputs;
                this.snapshot.targets = targets;
                this.refresh_deck(cx);
            });
        }));
    }
}
