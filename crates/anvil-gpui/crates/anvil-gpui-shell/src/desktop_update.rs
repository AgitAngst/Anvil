//! Обновление GPUI-оболочки на локальной подмене (задача 9.4, этап 9).
//!
//! Безопасный контракт до этапа 11 (переключение упаковки на GPUI):
//! текущий выпуск по `v*` собирает egui-приложение (`anvil`, архив
//! `anvil-<версия>-windows-x64.zip` с `anvil.exe`), а GPUI-оболочка —
//! отдельный бинарник `anvil-gpui-shell` версии набора 0.1.1. Настоящий
//! `anvil_update::Updater` здесь подключён быть не может: он скачает
//! egui-архив и поставит его вместо GPUI (или упадёт на имени exe).
//! Поэтому до этапа 11 проверка, установка и перезапуск — локальная
//! подмена: без сети и без замены файлов, но с тем же жизненным циклом
//! (проверка → доступно → установка с ходом → готово → перезапуск),
//! ошибками, пропущенной версией и сохранением исходных аргументов
//! (`--working …` доходит до нового процесса как был запущен).
//! Реальная установка разблокируется только packaging-вердиктом
//! [`real_install_verdict`], а он до этапа 11 всегда отказывает.
//! На этапе 11 упаковка начнёт класть GPUI-exe в `anvil-<версия>-…zip`,
//! и тогда подмену заменяет настоящий `Updater` (фича `ui` у
//! `anvil-update` оболочке не включается никогда: egui в GPUI нет).

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::palette::Palette;
use anvil_gpui::{Button, Mono, Note, Progress, sizes};
use gpui::prelude::*;
use gpui::{Context, Div, FocusHandle, Task, Window, div, px};

use super::{ShellView, Tone};

/// Версия GPUI-приложения (этап 11 поднимет её же в упаковке):
/// egui-приложение сейчас на 1.8.0, версия набора GPUI (0.1.1) — не версия приложения.
pub(super) const CURRENT_VERSION: &str = "1.9.0";

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Кандидат локальной подмены: следующая патч-версия после текущей.
fn candidate_version() -> Option<String> {
    let current = anvil_update::Version::parse(CURRENT_VERSION)?;
    let mut next = current.clone();
    next.patch += 1;
    next.pre = None;
    (next > current).then(|| next.to_string())
}

/// Кандидат новее текущей — он и предлагается; нет кандидата — версия актуальна.
fn local_candidate() -> Option<String> {
    let current = anvil_update::Version::parse(CURRENT_VERSION)?;
    candidate_version().filter(|text| anvil_update::Version::parse(text).is_some_and(|v| v > current))
}

/// Имя exe без пути, в нижнем регистре: сравнивать имена файлов архива и запуска.
fn exe_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Вердикт настоящей установки из архива выпуска. До этапа 11 — всегда отказ:
/// имя может совпасть (`anvil.exe`), но доказать, что внутри GPUI, а не egui,
/// по имени нельзя, а ошибиться ценой замены оболочки — нельзя вдвойне.
#[allow(dead_code)] // до этапа 11 зовут только тесты; точка подключения настоящего установщика
pub(super) fn real_install_verdict(running_exe: &Path, archive_exe_name: &str) -> Result<(), String> {
    let running = exe_name(running_exe);
    let archived = archive_exe_name.trim().to_lowercase();
    if running.is_empty() || archived != running {
        return Err(format!(
            "the archive contains {archived}, but {running} is running: refusing to replace a different build"
        ));
    }
    Err("the GPUI build is not packaged yet (stage 11): a same-name archive could be the egui build".into())
}

/// Запустить exe с сохранёнными аргументами запуска (подмена перезапуска:
/// аргументы — те же, с какими стартовала эта оболочка, включая `--working`).
fn spawn_restart(exe: &Path, args: &[OsString]) -> Result<(), String> {
    if exe.as_os_str().is_empty() {
        return Err("the current exe path is unknown".into());
    }
    let dir = std::env::current_dir().unwrap_or_else(|_| exe.parent().unwrap_or(Path::new(".")).to_path_buf());
    std::process::Command::new(exe).args(args).current_dir(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Где сейчас локальная подмена обновления.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Phase {
    /// Ещё не проверяли.
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
    },
    Installing {
        version: String,
        done: u64,
        total: u64,
    },
    /// Новая версия «установлена» локально — нужен перезапуск.
    Ready {
        version: String,
        exe: PathBuf,
    },
    Failed {
        version: Option<String>,
        error: String,
    },
    Restarting {
        version: String,
    },
}

/// Событие фоновой подмены на главный поток (канал, как `working`/`activity`).
#[derive(Debug, Clone)]
enum Event {
    Checked { generation: u64, manual: bool, found: Option<String> },
    Progress { generation: u64, done: u64, total: u64 },
    Installed { generation: u64, exe: PathBuf },
    Failed { generation: u64, error: String },
}

/// Тройка настроек обновления, которую видела последняя синхронизация.
type SettingsSnapshot = (bool, bool, Option<String>);

/// Состояние подмены в виде. Создаётся один раз (`Default`), оживает только
/// в рабочей сессии (`desktop_update_init` после `attach_working`).
pub(super) struct State {
    phase: Phase,
    dismissed: bool,
    initialized: bool,
    generation: u64,
    settings: Option<SettingsSnapshot>,
    /// Аргументы запуска без argv[0] — `--working` и прочие доходят до перезапуска как есть.
    args: Vec<OsString>,
    exe: PathBuf,
    tx: Option<async_channel::Sender<Event>>,
    _listener: Option<Task<()>>,
    _work: Option<Task<()>>,
    focus: HashMap<String, FocusHandle>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            dismissed: false,
            initialized: false,
            generation: 0,
            settings: None,
            args: Vec::new(),
            exe: PathBuf::new(),
            tx: None,
            _listener: None,
            _work: None,
            focus: HashMap::new(),
        }
    }
}

impl State {
    /// Ручка фокуса кнопки панели по ключу: создаётся один раз при первом показе.
    fn focus(&mut self, cx: &mut Context<ShellView>, id: &str) -> FocusHandle {
        self.focus.entry(id.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    fn busy(&self) -> bool {
        matches!(
            self.phase,
            Phase::Checking | Phase::Installing { .. } | Phase::Ready { .. } | Phase::Restarting { .. }
        )
    }

    /// Начать проверку. `None` — занято (вторая проверка не стартует).
    fn begin_check(&mut self) -> Option<u64> {
        if self.busy() {
            return None;
        }
        self.generation += 1;
        self.dismissed = false;
        self.phase = Phase::Checking;
        Some(self.generation)
    }

    /// Начать локальную установку доступного (или упавшего) обновления.
    fn begin_install(&mut self) -> Option<u64> {
        let version = match &self.phase {
            Phase::Available { version } => version.clone(),
            Phase::Failed { version: Some(version), .. } => version.clone(),
            _ => return None,
        };
        self.generation += 1;
        self.dismissed = false;
        self.phase = Phase::Installing { version, done: 0, total: INSTALL_STEPS_TOTAL };
        Some(self.generation)
    }

    /// Отменить идущее (выключили проверку в настройках): поколение растёт,
    /// протухшие события отбрасываются в [`State::apply`].
    fn cancel_running(&mut self) {
        self.generation += 1;
        self._work = None;
        if matches!(self.phase, Phase::Checking | Phase::Installing { .. }) {
            self.phase = Phase::Idle;
        }
    }

    /// Применить событие подмены; протухшее поколение и чужую фазу — прочь.
    /// `true` — состояние изменилось, нужен кадр.
    fn apply(&mut self, event: Event) -> bool {
        let generation = match &event {
            Event::Checked { generation, .. }
            | Event::Progress { generation, .. }
            | Event::Installed { generation, .. }
            | Event::Failed { generation, .. } => *generation,
        };
        if generation != self.generation {
            return false;
        }
        match event {
            Event::Checked { manual, found, .. } => {
                if self.phase != Phase::Checking {
                    return false;
                }
                let skip = self.settings.as_ref().and_then(|s| s.2.clone());
                self.phase = match found {
                    Some(version) if !manual && skip.as_deref() == Some(version.as_str()) => Phase::UpToDate,
                    Some(version) => Phase::Available { version },
                    None => Phase::UpToDate,
                };
                true
            }
            Event::Progress { done, total, .. } => {
                if let Phase::Installing { done: d, total: t, .. } = &mut self.phase {
                    *d = done;
                    *t = total.max(1);
                    true
                } else {
                    false
                }
            }
            Event::Installed { exe, .. } => {
                let Phase::Installing { version, .. } = &self.phase else { return false };
                self.phase = Phase::Ready { version: version.clone(), exe };
                true
            }
            Event::Failed { error, .. } => {
                let version = match &self.phase {
                    Phase::Available { version } | Phase::Installing { version, .. } => Some(version.clone()),
                    Phase::Failed { version, .. } => version.clone(),
                    _ => None,
                };
                self.phase = Phase::Failed { version, error };
                true
            }
        }
    }

    /// «Позже»: спрятать доступное/готовое до следующей проверки.
    fn dismiss(&mut self) {
        self.dismissed = true;
    }

    /// Версия доступного обновления — её кнопка «Пропустить» пишет в настройки.
    fn available_version(&self) -> Option<String> {
        match &self.phase {
            Phase::Available { version } => Some(version.clone()),
            _ => None,
        }
    }

    /// Заметить смену настроек обновления. `true` — тройка изменилась.
    fn observe_settings(&mut self, next: SettingsSnapshot) -> bool {
        let changed = self.settings.as_ref() != Some(&next);
        self.settings = Some(next);
        changed
    }

    /// Аргументы перезапуска: исходные, без argv[0].
    fn restart_args(&self) -> Vec<OsString> {
        self.args.clone()
    }
}

/// Единиц хода у локальной установки: шаги подмены, не байты.
const INSTALL_STEPS_TOTAL: u64 = 100;

impl ShellView {
    /// Один раз после `attach_working`, только для `--working` с правом записи:
    /// в демо и `--config` — ни канала, ни уборки следов, ни проверки.
    pub(super) fn desktop_update_init(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desktop_update.initialized || !self.can_edit() {
            return;
        }
        self.desktop_update.initialized = true;
        self.desktop_update.args = std::env::args_os().skip(1).collect();
        self.desktop_update.exe = std::env::current_exe().unwrap_or_default();
        self.desktop_update.settings = Some((
            self.config.common.check_updates,
            self.config.common.prerelease,
            self.config.common.skip_version.clone(),
        ));
        // Следы прошлого настоящего обновления (`*.old-…`, папка загрузки) — как egui при старте.
        anvil_update::cleanup();
        let (tx, rx) = async_channel::bounded(64);
        self.desktop_update.tx = Some(tx);
        self.desktop_update._listener = Some(cx.spawn_in(window, async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                if this
                    .update(cx, |view, cx| {
                        if view.desktop_update.apply(event) {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        }));
        if self.config.common.check_updates {
            self.desktop_update_start_check(false, cx);
        }
    }

    /// Перечитать настройки после сохранения и F5: изменилась тройка
    /// (проверка/пред-выпуски/пропуск) — выключенную проверку отменить,
    /// включённую в покое — запустить заново.
    pub(super) fn desktop_update_sync(&mut self, cx: &mut Context<Self>) {
        if !self.desktop_update.initialized {
            return;
        }
        let snapshot =
            (self.config.common.check_updates, self.config.common.prerelease, self.config.common.skip_version.clone());
        if !self.desktop_update.observe_settings(snapshot) {
            return;
        }
        if !self.config.common.check_updates {
            self.desktop_update.cancel_running();
            cx.notify();
        } else if matches!(self.desktop_update.phase, Phase::Idle | Phase::UpToDate) {
            self.desktop_update_start_check(false, cx);
        }
    }

    /// Проверка локальной подменой в фоне: сеть не трогается, кандидат
    /// вычисляется из констант выше, ответ приходит каналом.
    pub(super) fn desktop_update_start_check(&mut self, manual: bool, cx: &mut Context<Self>) {
        if !self.desktop_update.initialized || !self.can_edit() {
            return;
        }
        let Some(generation) = self.desktop_update.begin_check() else { return };
        let Some(tx) = self.desktop_update.tx.clone() else { return };
        let found = local_candidate();
        self.desktop_update._work = Some(cx.spawn(async move |_, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let _ = tx.try_send(Event::Checked { generation, manual, found });
        }));
        cx.notify();
    }

    /// Установка локальной подменой: ход — в канал, файлы не трогаются.
    pub(super) fn desktop_update_start_install(&mut self, cx: &mut Context<Self>) {
        if !self.desktop_update.initialized || !self.can_edit() {
            return;
        }
        let Some(generation) = self.desktop_update.begin_install() else { return };
        let (Some(tx), exe) = (self.desktop_update.tx.clone(), self.desktop_update.exe.clone()) else { return };
        self.desktop_update._work = Some(cx.spawn(async move |_, cx| {
            for done in [25_u64, 50, 75, INSTALL_STEPS_TOTAL] {
                cx.background_executor().timer(Duration::from_millis(180)).await;
                let _ = tx.try_send(Event::Progress { generation, done, total: INSTALL_STEPS_TOTAL });
            }
            let _ = tx.try_send(Event::Installed { generation, exe });
        }));
        cx.notify();
    }

    /// «Пропустить» версию: пишет `skip_version` тем же путём, что переключатели
    /// настроек (откат при отказе записи). Успех — снимок синхронизации обновлён,
    /// чтобы свой же `sync` не устроил лишнюю проверку.
    pub(super) fn desktop_update_skip_current(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.desktop_update.available_version() else { return };
        let old = self.config.common.skip_version.clone();
        self.config.common.skip_version = Some(version);
        if self.save_settings(cx) {
            self.desktop_update.phase = Phase::UpToDate;
            self.desktop_update.dismissed = false;
            let snapshot = (
                self.config.common.check_updates,
                self.config.common.prerelease,
                self.config.common.skip_version.clone(),
            );
            self.desktop_update.settings = Some(snapshot);
        } else {
            self.config.common.skip_version = old;
        }
        cx.notify();
    }

    /// Перезапуск в новую версию с исходными аргументами (`--working` сохранён):
    /// новый процесс поднялся — это окно убирается по-настоящему; не поднялся —
    /// окно живо, ошибка видна в панели и тостом.
    pub(super) fn desktop_update_restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Phase::Ready { version, exe } = self.desktop_update.phase.clone() else { return };
        let args = self.desktop_update.restart_args();
        match spawn_restart(&exe, &args) {
            Ok(()) => {
                self.desktop_update.phase = Phase::Restarting { version };
                self.desktop_update._work = None;
                window.remove_window();
            }
            Err(error) => {
                self.desktop_update.phase = Phase::Failed { version: Some(version), error: error.clone() };
                self.push_toast(format!("{}: {error}", t("Не удалось перезапуститься")), Tone::Danger, cx);
            }
        }
        cx.notify();
    }

    /// Панель обновлений для экрана настроек (встраивает вызывающий под секцией
    /// «Обновления»): состояние подмены, ход, ошибка и действия по фазе.
    pub(super) fn desktop_update_panel(
        &mut self,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let editable = self.can_edit() && self.desktop_update.initialized;
        let ru = self.config.common.language == anvil_core::Lang::Ru;
        let phase = self.desktop_update.phase.clone();
        let dismissed = self.desktop_update.dismissed;
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y)).w_full();

        let check_btn = |this: &mut Self, cx: &mut Context<Self>| this.desktop_update.focus(cx, "check");
        match &phase {
            Phase::Idle | Phase::UpToDate => {
                let text = if phase == Phase::UpToDate {
                    t("Установлена последняя версия")
                } else {
                    t("Проверка обновлений ещё не выполнялась")
                };
                let focus = check_btn(self, cx);
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Note::decorative(palette, text))
                        .child(
                            Button::secondary(palette, "shell-update-check", t("Проверить обновления"))
                                .label(t("Проверить обновления"))
                                .disabled(!editable)
                                .focus(focus)
                                .on_click(cx, |this, _w, cx| this.desktop_update_start_check(true, cx)),
                        ),
                );
            }
            Phase::Checking => {
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Progress::indeterminate(palette, "shell-update-checking", t("Проверяю обновления…")))
                        .child(Note::decorative(palette, t("Проверяю обновления…"))),
                );
            }
            Phase::Available { version } if !dismissed => {
                let focus_install = self.desktop_update.focus(cx, "install");
                let focus_skip = self.desktop_update.focus(cx, "skip");
                let focus_later = self.desktop_update.focus(cx, "later");
                body = body
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(Note::decorative(palette, format!("{} v{version}", t("Доступна версия"))))
                            .child(Mono::decorative(palette, format!("{CURRENT_VERSION} → v{version}"))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(
                                Button::primary(palette, "shell-update-install", t("Установить обновление"))
                                    .label(t("Установить обновление"))
                                    .disabled(!editable)
                                    .focus(focus_install)
                                    .on_click(cx, |this, _w, cx| this.desktop_update_start_install(cx)),
                            )
                            .child(
                                Button::ghost(palette, "shell-update-skip", t("Пропустить"))
                                    .label(t("Пропустить"))
                                    .disabled(!editable)
                                    .focus(focus_skip)
                                    .on_click(cx, |this, _w, cx| this.desktop_update_skip_current(cx)),
                            )
                            .child(
                                Button::ghost(palette, "shell-update-later", t("Позже"))
                                    .label(t("Позже"))
                                    .focus(focus_later)
                                    .on_click(cx, |this, _w, cx| {
                                        this.desktop_update.dismiss();
                                        cx.notify();
                                    }),
                            ),
                    );
            }
            Phase::Available { .. } => {
                let focus = check_btn(self, cx);
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Note::decorative(palette, t("Обновление отложено")))
                        .child(
                            Button::secondary(palette, "shell-update-check", t("Проверить обновления"))
                                .label(t("Проверить обновления"))
                                .disabled(!editable)
                                .focus(focus)
                                .on_click(cx, |this, _w, cx| this.desktop_update_start_check(true, cx)),
                        ),
                );
            }
            Phase::Installing { done, total, .. } => {
                let fraction = (*done as f32 / (*total).max(1) as f32).clamp(0.0, 1.0);
                body = body.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Progress::new(
                            palette,
                            "shell-update-installing",
                            t("Установка обновления"),
                            Some(fraction),
                        ))
                        .child(Note::decorative(palette, t("Установка обновления"))),
                );
            }
            Phase::Ready { version, .. } => {
                let focus_restart = self.desktop_update.focus(cx, "restart");
                let focus_later = self.desktop_update.focus(cx, "later");
                body = body
                    .child(Note::decorative(palette, format!("{}: v{version}", t("Обновление установлено"))))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(
                                Button::primary(palette, "shell-update-restart", t("Перезапуститься"))
                                    .label(t("Перезапустить программу, чтобы перейти на новую версию"))
                                    .disabled(!editable)
                                    .focus(focus_restart)
                                    .on_click(cx, |this, window, cx| this.desktop_update_restart(window, cx)),
                            )
                            .child(
                                Button::ghost(palette, "shell-update-later", t("Позже"))
                                    .label(t("Позже"))
                                    .focus(focus_later)
                                    .on_click(cx, |this, _w, cx| {
                                        this.desktop_update.dismiss();
                                        cx.notify();
                                    }),
                            ),
                    );
                if dismissed {
                    body = body.child(Note::decorative(palette, t("Обновление отложено")));
                }
            }
            Phase::Failed { version, error } => {
                let focus_retry = self.desktop_update.focus(cx, "retry");
                let focus_hide = self.desktop_update.focus(cx, "hide");
                let described = anvil_update::errors::describe(error, ru);
                let version = version.clone();
                body = body
                    .child(Note::decorative(palette, format!("{}: {described}", t("Обновление не удалось"))))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(
                                Button::secondary(palette, "shell-update-retry", t("Повторить"))
                                    .label(t("Повторить"))
                                    .disabled(!editable)
                                    .focus(focus_retry)
                                    .on_click(cx, move |this, _w, cx| {
                                        if version.is_some() {
                                            this.desktop_update_start_install(cx);
                                        } else {
                                            this.desktop_update_start_check(true, cx);
                                        }
                                    }),
                            )
                            .child(
                                Button::ghost(palette, "shell-update-hide", t("Скрыть"))
                                    .label(t("Скрыть"))
                                    .focus(focus_hide)
                                    .on_click(cx, |this, _w, cx| {
                                        this.desktop_update.phase = Phase::Idle;
                                        this.desktop_update.dismissed = false;
                                        cx.notify();
                                    }),
                            ),
                    );
            }
            Phase::Restarting { .. } => {
                body = body.child(Note::decorative(palette, t("Перезапускаюсь…")));
            }
        }

        if !editable {
            body = body.child(Note::decorative(
                palette,
                t("В демо и режиме --config обновления не проверяются: нужна рабочая сессия (--working)."),
            ));
        }
        body = body.child(Note::decorative(
            palette,
            t("До этапа 11 обновление проверяется локально, без сети: выпуск пока собирает egui-версию, и ставить её вместо GPUI-оболочки нельзя."),
        ));
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state_at_available() -> State {
        let mut state = State::default();
        state.settings = Some((true, false, None));
        let generation = state.begin_check().unwrap();
        assert!(state.apply(Event::Checked { generation, manual: false, found: local_candidate() }));
        state
    }

    #[test]
    fn candidate_is_the_next_patch_after_current() {
        assert_eq!(candidate_version().as_deref(), Some("1.9.1"));
        assert_eq!(local_candidate().as_deref(), Some("1.9.1"));
        assert_eq!(CURRENT_VERSION, "1.9.0");
    }

    #[test]
    fn check_respects_skipversion_unless_manual() {
        let mut state = State::default();
        state.settings = Some((true, false, Some("1.9.1".into())));
        let generation = state.begin_check().unwrap();
        assert!(state.apply(Event::Checked { generation, manual: false, found: Some("1.9.1".into()) }));
        assert_eq!(state.phase, Phase::UpToDate, "автопроверка пропущенную не предлагает");

        let generation = state.begin_check().unwrap();
        assert!(state.apply(Event::Checked { generation, manual: true, found: Some("1.9.1".into()) }));
        assert_eq!(state.phase, Phase::Available { version: "1.9.1".into() }, "ручная проверка показывает всё равно");
    }

    #[test]
    fn busy_phases_block_a_second_check_and_stale_events_are_ignored() {
        let mut state = state_at_available();
        let generation = state.begin_install().unwrap();
        assert_eq!(state.begin_check(), None, "во время установки проверка не стартует");
        assert!(
            !state.apply(Event::Checked { generation: generation - 1, manual: true, found: None }),
            "протухшее поколение — прочь"
        );
        assert!(!state.apply(Event::Progress { generation: generation - 1, done: 99, total: 100 }));
        assert!(matches!(state.phase, Phase::Installing { .. }));
    }

    #[test]
    fn install_progress_then_ready_and_failure_keeps_retry_version() {
        let mut state = state_at_available();
        let generation = state.begin_install().unwrap();
        assert!(state.apply(Event::Progress { generation, done: 50, total: 100 }));
        assert!(state.apply(Event::Failed { generation, error: "boom".into() }));
        assert_eq!(
            state.phase,
            Phase::Failed { version: Some("1.9.1".into()), error: "boom".into() },
            "после сбоя версия для повтора сохранена"
        );

        let generation = state.begin_install().expect("повтор из Failed");
        let exe = PathBuf::from(r"E:\demo\anvil-gpui-shell.exe");
        assert!(state.apply(Event::Installed { generation, exe: exe.clone() }));
        assert_eq!(state.phase, Phase::Ready { version: "1.9.1".into(), exe });
        assert_eq!(state.begin_install(), None, "из Ready установка не стартует — нужен перезапуск");
    }

    #[test]
    fn real_install_is_refused_until_stage_11_packaging() {
        // Архив несёт чужой exe (сегодняшний egui `anvil.exe` против GPUI-бинарника).
        let error = real_install_verdict(Path::new(r"E:\app\anvil-gpui-shell.exe"), "anvil.exe").unwrap_err();
        assert!(error.contains("refusing to replace a different build"), "{error}");
        // Даже совпавшее имя до этапа 11 не доказывает, что внутри GPUI.
        let error = real_install_verdict(Path::new(r"E:\app\anvil.exe"), "anvil.exe").unwrap_err();
        assert!(error.contains("stage 11"), "{error}");
        let error =
            real_install_verdict(Path::new(r"E:\app\anvil-gpui-shell.exe"), "anvil-gpui-shell.exe").unwrap_err();
        assert!(error.contains("stage 11"), "{error}");
    }

    #[test]
    fn restart_preserves_the_original_arguments_including_working() {
        let mut state = State::default();
        state.args =
            vec![OsString::from("--working"), OsString::from(r"E:\profile\anvil.toml"), OsString::from("--dark")];
        assert_eq!(state.restart_args(), state.args);
        assert_eq!(state.restart_args()[1], r"E:\profile\anvil.toml", "--working доходит как запущен");
        // Пустой exe — явная ошибка, а не попытка запуска чего попало.
        assert!(spawn_restart(Path::new(""), &state.restart_args()).is_err());
    }

    #[test]
    fn settings_snapshot_detects_changes_and_cancel_drops_stale_check() {
        let mut state = State::default();
        assert!(state.observe_settings((true, false, None)));
        assert!(!state.observe_settings((true, false, None)), "та же тройка — без работы");
        assert!(state.observe_settings((false, false, None)));

        let generation = state.begin_check().unwrap();
        state.cancel_running();
        assert_eq!(state.phase, Phase::Idle);
        assert!(!state.apply(Event::Checked { generation, manual: false, found: Some("1.9.1".into()) }));
        assert_eq!(state.phase, Phase::Idle, "отменённая проверка не воскресает");
    }

    #[test]
    fn dismiss_and_skip_helpers_track_the_available_version() {
        let mut state = state_at_available();
        assert_eq!(state.available_version().as_deref(), Some("1.9.1"));
        state.dismiss();
        assert!(state.dismissed);
        state.phase = Phase::UpToDate;
        assert_eq!(state.available_version(), None);
    }
}
