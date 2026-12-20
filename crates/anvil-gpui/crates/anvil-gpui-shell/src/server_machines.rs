//! Диалоги машин серверов GPUI (этап 8, `migrate-anvil-desktop`): добавление и
//! изменение машины ([`ShellView::server_edit`]) и уборка машины из списка
//! ([`ShellView::server_remove`]) — как окна egui `ui/servers.rs` (`Edit`,
//! `finish_edit`, `Ask::Remove`) поверх записей `anvil_core::machine`.
//! Экрана здесь нет: список, шапка и вкладки рисует оркестратор, а этот модуль
//! даёт только `server_machines_overlay`/`server_machines_open` для корня окна.
//!
//! Запись — только при `can_edit()` (рабочий профиль) и только через
//! `save_settings`; при отказе прежний список машин возвращается целиком.
//! Пароль и ключевая фраза живут только в полях формы и в момент сохранения
//! уходят в хранилище учётных данных (`anvil_servers`), в настройки и в
//! журналы они не попадают; пустой секрет при изменении — «не менять»
//! (как в egui), вход через ssh-agent стирает прежний секрет. Смена адреса
//! или порта при изменении сбрасывает подтверждённый отпечаток ключа машины:
//! другая цель — доверие подтверждается заново, а модули, архитектура и время
//! проверки прежней записи сохраняются. После сохранения машина выбирается
//! (`server_select`) и проверяется (`Job::Check`), как `finish_edit` в egui.
//! Ограничение набора: у `TextInput` GPUI нет маскировки пароля — поле
//! «Пароль» показывается открыто (в egui оно `password(true)`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

use anvil_core::machine::{Login, Machine};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Button, ConfirmDialog, Dialog, DialogState, ErrorLine, Note, SectionLabel, TextInput, Tone, install_key_guard,
};
use anvil_servers::{SecretStore, SystemStore};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Subscription, Window, div, px};

use super::ShellView;

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Как входить — выбор в окне машины (egui `LoginKind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum LoginKind {
    #[default]
    Password,
    Key,
    Agent,
}

impl LoginKind {
    fn of(login: &Login) -> LoginKind {
        match login {
            Login::Password => LoginKind::Password,
            Login::Key(_) => LoginKind::Key,
            Login::Agent => LoginKind::Agent,
        }
    }
}

/// Состояние диалогов машин: формы, запрос уборки и ручки фокуса. Живёт в
/// `ShellView` полем `server_machines`. Секретов поля не содержат: пароль и
/// фраза — только в холдере текстов формы на время открытого окна.
#[derive(Default)]
pub(super) struct State {
    pub(super) edit_state: DialogState,
    _edit_guard: Option<Subscription>,
    pub(super) remove_state: DialogState,
    _remove_guard: Option<Subscription>,
    /// Машина, которую изменяют; `None` при открытом окне — новая машина.
    editing_id: Option<String>,
    kind: LoginKind,
    /// Причина отказа последнего сохранения (ключ словаря), как `Edit::error`.
    error: Option<&'static str>,
    kind_focus: Vec<FocusHandle>,
    pub(super) fields: HashMap<String, Entity<TextInput>>,
    /// Текущий текст полей формы по ключу поля (приём холдера текста оболочки).
    texts: Rc<RefCell<HashMap<String, String>>>,
    /// Машина, которую просят убрать из списка, и её имя для заголовка.
    remove_id: Option<String>,
    remove_name: String,
    /// Ручки фокуса controls по ключу: создаются один раз.
    dyn_focus: HashMap<String, FocusHandle>,
}

impl State {
    fn focus(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Перехватчики клавиш диалогов — лениво, при первом открытии: `Default`
    /// состояния контекста оболочки ещё не имеет.
    fn ensure_guards(&mut self, cx: &mut Context<ShellView>) {
        if self._edit_guard.is_none() {
            self._edit_guard = Some(install_key_guard(self.edit_state.clone(), cx));
        }
        if self._remove_guard.is_none() {
            self._remove_guard = Some(install_key_guard(self.remove_state.clone(), cx));
        }
    }

    fn clear_remove(&mut self) {
        self.remove_id = None;
        self.remove_name.clear();
    }

    /// Вычистить секреты из холдера при закрытии окна (текст самих полей
    /// перезапишет следующее открытие формы).
    fn clear_form_secrets(&mut self) {
        let mut texts = self.texts.borrow_mut();
        texts.remove("password");
        texts.remove("passphrase");
    }
}

/// Новый постоянный номер машины (как `servers::new_id` в egui-ядре).
fn server_machines_new_id() -> String {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("m{nanos:x}{:x}", NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Запись из полей окна или ключ причины, по которой она не годится —
/// проверки те же, что `Edit::machine` в egui. Пустое название — адрес машины;
/// дубль названия у другой машины не принимается.
fn server_machines_build(
    host: &str,
    name: &str,
    port: &str,
    user: &str,
    kind: LoginKind,
    key_path: &str,
    others: &[Machine],
    editing_id: Option<&str>,
) -> Result<Machine, &'static str> {
    let host = host.trim();
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(t("Введите адрес машины без пробелов: имя или IP-адрес."));
    }
    let port: u16 = match port.trim().parse() {
        Ok(p) if p > 0 => p,
        _ => return Err(t("Порт SSH — число от 1 до 65535.")),
    };
    let user = user.trim();
    if user.is_empty() || user.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(t("Введите логин без пробелов."));
    }
    let name = if name.trim().is_empty() { host.to_owned() } else { name.trim().to_owned() };
    if others.iter().any(|m| m.name == name && Some(m.id.as_str()) != editing_id) {
        return Err(t("Машина с таким названием уже есть."));
    }
    let login = match kind {
        LoginKind::Password => Login::Password,
        LoginKind::Agent => Login::Agent,
        LoginKind::Key => {
            if key_path.trim().is_empty() {
                return Err(t("Укажите файл закрытого ключа."));
            }
            Login::Key(PathBuf::from(key_path.trim()))
        }
    };
    Ok(Machine { name, host: host.to_owned(), port, user: user.to_owned(), login, ..Machine::default() })
}

/// Вписать построенную запись в список (как `finish_edit` в egui): у
/// изменяемой машины сохраняются номер, найденные модули, архитектура и время
/// проверки; отпечаток ключа остаётся только при том же адресе и порте —
/// смена цели сбрасывает доверие. Изменяемая машина, которой в списке уже
/// нет, добавляется новой с заданным номером. Возвращается записанная копия.
fn server_machines_apply(
    servers: &mut Vec<Machine>,
    mut built: Machine,
    editing_id: Option<&str>,
    new_id: &str,
) -> Machine {
    if let Some(old) = editing_id.and_then(|id| servers.iter_mut().find(|m| m.id == id)) {
        built.id = old.id.clone();
        built.modules = std::mem::take(&mut old.modules);
        built.arch = std::mem::take(&mut old.arch);
        built.checked = old.checked;
        if old.host == built.host && old.port == built.port {
            built.fingerprint = std::mem::take(&mut old.fingerprint);
        }
        *old = built.clone();
        return built;
    }
    built.id = new_id.to_owned();
    servers.push(built.clone());
    built
}

/// Убрать машину из списка по номеру; `true` — такая была.
fn server_machines_remove_from(servers: &mut Vec<Machine>, id: &str) -> bool {
    let before = servers.len();
    servers.retain(|m| m.id != id);
    servers.len() != before
}

/// Секрет машины в хранилище после успешной записи настроек (как в egui):
/// непустой пароль или фраза записываются, пустой при изменении — «не
/// менять», вход через ssh-agent прежний секрет стирает. Ошибка стирания
/// молчит, ошибка записи возвращается причиной без самого секрета.
fn server_machines_store_secret(
    store: &dyn SecretStore,
    id: &str,
    kind: LoginKind,
    secret: &str,
) -> Result<(), String> {
    match kind {
        LoginKind::Agent => {
            let _ = store.forget_machine(id);
            Ok(())
        }
        _ if secret.is_empty() => Ok(()),
        _ => store.set_machine(id, secret).map_err(|e| e.to_string()),
    }
}

/// «Имя» в кавычках языка окна, как `q` в egui-виде серверов.
fn server_machines_q(name: &str) -> String {
    if anvil_core::i18n::is_english() { format!("\"{name}\"") } else { format!("«{name}»") }
}

impl ShellView {
    /// Текст поля формы по ключу из общего холдера (пишет `on_change` поля).
    fn server_machines_text(&self, key: &str) -> String {
        self.server_machines.texts.borrow().get(key).cloned().unwrap_or_default()
    }

    /// Поле формы по ключу: создаётся один раз при первом показе диалога,
    /// начальный текст — из холдера (его заполняет `server_edit`).
    fn server_machines_field(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        key: &'static str,
        label: &'static str,
        placeholder: &'static str,
        mono: bool,
    ) -> Entity<TextInput> {
        let id = format!("shell-server-machines-{key}");
        if let Some(field) = self.server_machines.fields.get(&id) {
            return field.clone();
        }
        let focus = self.server_machines.focus(cx, &format!("edit-{key}"));
        let disabled = !self.can_edit();
        let initial = self.server_machines_text(key);
        let texts = Rc::clone(&self.server_machines.texts);
        let owner = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, label, focus)
                .element_id(ElementId::from(id.clone()))
                .placeholder(placeholder)
                .value(initial)
                .mono(mono)
                .clearable(false)
                .disabled(disabled)
                .on_change(move |value, _window, cx| {
                    texts.borrow_mut().insert(key.to_owned(), value.to_owned());
                    let _ = owner.update(cx, |_, cx| cx.notify());
                })
        });
        self.server_machines.fields.insert(id, field.clone());
        field
    }

    /// Открыть окно машины: пустое для новой (`None`), заполненное для
    /// существующей — как «Новый сервер…» и «Изменить…» в egui. Пароль и фраза
    /// никогда не подставляются: пустое поле значит «не менять».
    pub(super) fn server_edit(&mut self, machine: Option<Machine>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        self.server_machines.ensure_guards(cx);
        let values: Vec<(&'static str, String)> = match &machine {
            Some(machine) => {
                let key_path = match &machine.login {
                    Login::Key(path) => path.to_string_lossy().into_owned(),
                    _ => String::new(),
                };
                self.server_machines.editing_id = Some(machine.id.clone());
                self.server_machines.kind = LoginKind::of(&machine.login);
                vec![
                    ("host", machine.host.clone()),
                    ("name", machine.name.clone()),
                    ("port", machine.port.to_string()),
                    ("user", machine.user.clone()),
                    ("key-path", key_path),
                    ("password", String::new()),
                    ("passphrase", String::new()),
                ]
            }
            None => {
                self.server_machines.editing_id = None;
                self.server_machines.kind = LoginKind::Password;
                vec![
                    ("host", String::new()),
                    ("name", String::new()),
                    ("port", anvil_core::machine::SSH_PORT.to_string()),
                    ("user", "root".to_owned()),
                    ("key-path", String::new()),
                    ("password", String::new()),
                    ("passphrase", String::new()),
                ]
            }
        };
        self.server_machines.error = None;
        {
            let mut texts = self.server_machines.texts.borrow_mut();
            texts.clear();
            for (key, value) in &values {
                texts.insert(key.to_string(), value.clone());
            }
        }
        // Поля, уже созданные прежними окнами, получают текст сразу; первые
        // поля создаст overlay уже из холдера выше.
        let fields: HashMap<&'static str, Entity<TextInput>> = values
            .iter()
            .filter_map(|(key, _)| {
                let id = format!("shell-server-machines-{key}");
                self.server_machines.fields.get(&id).map(|field| (*key, field.clone()))
            })
            .collect();
        for (key, value) in &values {
            if let Some(field) = fields.get(key) {
                field.update(cx, |field, cx| field.set_value(value, window, cx));
            }
        }
        self.server_machines.edit_state.open(window, cx);
        cx.notify();
    }

    /// Сохранить машину из формы: проверки те же, что в egui; запись — только
    /// через `save_settings`, при отказе прежний список возвращается и окно
    /// остаётся открытым. После успешной записи секрет уходит в хранилище,
    /// машина выбирается и проверяется, как `finish_edit` в egui.
    fn server_machines_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let kind = self.server_machines.kind;
        let editing_id = self.server_machines.editing_id.clone();
        let built = match server_machines_build(
            &self.server_machines_text("host"),
            &self.server_machines_text("name"),
            &self.server_machines_text("port"),
            &self.server_machines_text("user"),
            kind,
            &self.server_machines_text("key-path"),
            &self.config.servers,
            editing_id.as_deref(),
        ) {
            Ok(built) => built,
            Err(error) => {
                self.server_machines.error = Some(error);
                cx.notify();
                return;
            }
        };
        let password = self.server_machines_text("password");
        let passphrase = self.server_machines_text("passphrase");
        let backup = self.config.servers.clone();
        let stored =
            server_machines_apply(&mut self.config.servers, built, editing_id.as_deref(), &server_machines_new_id());
        if !self.save_settings(cx) {
            self.config.servers = backup;
            cx.notify();
            return;
        }
        let secret = match kind {
            LoginKind::Password => password.as_str(),
            LoginKind::Key => passphrase.as_str(),
            LoginKind::Agent => "",
        };
        if let Err(problem) = server_machines_store_secret(&SystemStore::default(), &stored.id, kind, secret) {
            self.push_toast(format!("{}: {problem}", t("Пароль не сохранён")), Tone::Danger, cx);
        }
        self.server_machines.edit_state.complete(window, cx);
        self.server_machines.texts.borrow_mut().clear();
        self.server_machines.error = None;
        self.server_machines.editing_id = None;
        self.server_select(stored.id.clone(), cx);
        let _ = self.server_start(&stored.id, anvil_core::servers::Job::Check, cx);
        cx.notify();
    }

    /// Попросить убрать машину из списка: только в рабочем профиле, запрос
    /// держит номер и имя до подтверждения в overlay.
    pub(super) fn server_remove(&mut self, machine: Machine, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        self.server_machines.ensure_guards(cx);
        self.server_machines.remove_id = Some(machine.id);
        self.server_machines.remove_name = machine.name;
        self.server_machines.remove_state.open(window, cx);
        cx.notify();
    }

    /// Убрать подтверждённую машину: список пишется через `save_settings`,
    /// при отказе прежний список возвращается и секрет не трогается; после
    /// успешной записи секрет забывается. Если убрана выбранная машина —
    /// выбирается первая оставшаяся.
    fn server_machines_remove_confirmed(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.server_machines.remove_id.take() else { return };
        if !self.can_edit() {
            self.server_machines.clear_remove();
            cx.notify();
            return;
        }
        let was_selected = self.server_machine().is_some_and(|m| m.id == id);
        let backup = self.config.servers.clone();
        if !server_machines_remove_from(&mut self.config.servers, &id) {
            self.server_machines.clear_remove();
            cx.notify();
            return;
        }
        if !self.save_settings(cx) {
            self.config.servers = backup;
            self.server_machines.clear_remove();
            cx.notify();
            return;
        }
        let _ = SystemStore::default().forget_machine(&id);
        self.server_machines.clear_remove();
        if was_selected && let Some(first) = self.config.servers.first() {
            let first_id = first.id.clone();
            self.server_select(first_id, cx);
        }
        cx.notify();
    }

    /// Диалоги машин поверх корня окна: форма машины и подтверждение уборки.
    /// Навешивает оркестратор последним слоем, пока `server_machines_open()`.
    pub(super) fn server_machines_overlay(
        &mut self,
        mut root: Div,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lang = self.lang();
        let editable = self.can_edit();

        if self.server_machines.edit_state.is_open() {
            self.server_machines.ensure_guards(cx);
            if self.server_machines.kind_focus.is_empty() {
                self.server_machines.kind_focus = (0..3).map(|_| tab_stop_handle(cx)).collect();
            }
            let kind_focus = self.server_machines.kind_focus.clone();
            let editing = self.server_machines.editing_id.is_some();
            // Все поля создаются при первом показе (в т.ч. неактивного способа
            // входа), чтобы `server_edit` мог сразу класть в них текст.
            let host_field =
                self.server_machines_field(palette, cx, "host", t("Адрес"), "203.0.113.7  /  server.example.org", true);
            let name_field = self.server_machines_field(palette, cx, "name", t("Название"), t("Название"), false);
            let user_field = self.server_machines_field(palette, cx, "user", t("Логин"), t("Логин"), false);
            let port_field = self.server_machines_field(palette, cx, "port", t("Порт SSH"), t("Порт SSH"), true);
            let key_field = self.server_machines_field(
                palette,
                cx,
                "key-path",
                t("Файл закрытого ключа"),
                t("Файл закрытого ключа"),
                true,
            );
            let password_placeholder =
                if editing { t("оставьте пустым, чтобы не менять") } else { "" };
            let password_field =
                self.server_machines_field(palette, cx, "password", t("Пароль"), password_placeholder, false);
            let passphrase_placeholder =
                if editing { t("оставьте пустым, чтобы не менять") } else { "" };
            let passphrase_field = self.server_machines_field(
                palette,
                cx,
                "passphrase",
                t("Фраза ключа (если есть)"),
                passphrase_placeholder,
                false,
            );

            // Причина отказа прошлого сохранения — пока текущие поля всё ещё не
            // годятся; как только они исправлены, строка ошибки уходит сама.
            let draft = server_machines_build(
                &self.server_machines_text("host"),
                &self.server_machines_text("name"),
                &self.server_machines_text("port"),
                &self.server_machines_text("user"),
                self.server_machines.kind,
                &self.server_machines_text("key-path"),
                &self.config.servers,
                self.server_machines.editing_id.as_deref(),
            );
            let shown_error = if self.server_machines.error.is_some() { draft.err() } else { None };

            let mut form = div().flex().flex_col().gap(px(sizes::GAP_Y));
            form = form.child(SectionLabel::decorative(palette, t("Адрес")));
            form = form.child(host_field);
            form = form.child(SectionLabel::decorative(palette, t("Название")));
            form = form.child(name_field);
            let mut login_row = div().flex().flex_row().gap(px(sizes::GAP_X));
            let mut user_col = div().flex_1().flex().flex_col().gap(px(sizes::GAP_Y));
            user_col = user_col.child(SectionLabel::decorative(palette, t("Логин")));
            user_col = user_col.child(user_field);
            login_row = login_row.child(user_col);
            let mut port_col = div().flex_1().flex().flex_col().gap(px(sizes::GAP_Y));
            port_col = port_col.child(SectionLabel::decorative(palette, t("Порт SSH")));
            port_col = port_col.child(port_field);
            login_row = login_row.child(port_col);
            form = form.child(login_row);
            form = form.child(SectionLabel::decorative(palette, t("Как входить")));
            form = form.child(
                Segmented::new(
                    palette,
                    "shell-server-machines-kind",
                    t("Как входить"),
                    vec![
                        SegmentedOption::new(LoginKind::Password, t("Пароль")),
                        SegmentedOption::new(LoginKind::Key, t("Файл ключа")),
                        SegmentedOption::new(LoginKind::Agent, t("ssh-agent")),
                    ],
                    self.server_machines.kind,
                )
                .focus_handles(kind_focus.clone())
                .on_change(cx, |this, kind, _window, cx| {
                    this.server_machines.kind = kind;
                    this.server_machines.error = None;
                    cx.notify();
                }),
            );
            match self.server_machines.kind {
                LoginKind::Password => {
                    form = form.child(SectionLabel::decorative(palette, t("Пароль")));
                    form = form.child(password_field);
                    form = form.child(Note::decorative(
                        palette,
                        t("Пароль хранится в хранилище учётных данных системы, не в настройках Anvil."),
                    ));
                }
                LoginKind::Key => {
                    form = form.child(SectionLabel::decorative(palette, t("Файл закрытого ключа")));
                    let mut key_row = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                    let pick_focus = self.server_machines.focus(cx, "edit-pick-key");
                    key_row = key_row.child(
                        Button::secondary(palette, "shell-server-machines-pick-key", t("Выбрать…"))
                            .disabled(!editable)
                            .focus(pick_focus)
                            .on_click(cx, |this, window, cx| {
                                if !this.can_edit() {
                                    return;
                                }
                                let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
                                    files: true,
                                    directories: false,
                                    multiple: false,
                                    prompt: Some(t("Файл закрытого ключа").into()),
                                });
                                cx.spawn_in(window, async move |this, cx| {
                                    let Ok(Ok(Some(paths))) = picked.await else { return };
                                    let Some(path) = paths.into_iter().next() else { return };
                                    let text = path.to_string_lossy().into_owned();
                                    let _ = this.update_in(cx, |this, window, cx| {
                                        if let Some(field) =
                                            this.server_machines.fields.get("shell-server-machines-key-path").cloned()
                                        {
                                            field.update(cx, |field, cx| field.set_value(&text, window, cx));
                                        }
                                        cx.notify();
                                    });
                                })
                                .detach();
                            }),
                    );
                    key_row = key_row.child(div().flex_1().child(key_field));
                    form = form.child(key_row);
                    form = form.child(SectionLabel::decorative(palette, t("Фраза ключа (если есть)")));
                    form = form.child(passphrase_field);
                }
                LoginKind::Agent => {
                    form = form.child(Note::decorative(
                        palette,
                        t("Ключи берутся у ssh-agent: службы OpenSSH Authentication Agent или Pageant. Пароль не нужен."),
                    ));
                }
            }
            if let Some(error) = shown_error {
                form = form.child(ErrorLine::new(palette, "shell-server-machines-error", error));
            }
            let submit_focus = self.server_machines.focus(cx, "edit-submit");
            form = form.child(
                Button::primary(
                    palette,
                    "shell-server-machines-submit",
                    if editing { t("Сохранить") } else { t("Добавить") },
                )
                .disabled(!editable)
                .focus(submit_focus.clone())
                .on_click(cx, |this, window, cx| this.server_machines_submit(window, cx)),
            );
            let close_focus = self.server_machines.focus(cx, "edit-close");
            let mut cycle: Vec<FocusHandle> = ["edit-host", "edit-name", "edit-user", "edit-port"]
                .into_iter()
                .map(|key| self.server_machines.focus(cx, key))
                .collect();
            match self.server_machines.kind {
                LoginKind::Password => cycle.push(self.server_machines.focus(cx, "edit-password")),
                LoginKind::Key => {
                    cycle.push(self.server_machines.focus(cx, "edit-pick-key"));
                    cycle.push(self.server_machines.focus(cx, "edit-key-path"));
                    cycle.push(self.server_machines.focus(cx, "edit-passphrase"));
                }
                LoginKind::Agent => {}
            }
            cycle.extend(kind_focus.iter().cloned());
            cycle.push(submit_focus);
            let initial_focus = self.server_machines.focus(cx, "edit-host");
            root = root.child(
                Dialog::new(
                    palette,
                    lang,
                    "shell-server-machines-edit",
                    if editing { t("Изменить сервер") } else { t("Новый сервер") },
                    540.0,
                )
                .state(self.server_machines.edit_state.clone())
                .focus_close(close_focus)
                .focus_cycle(cycle)
                .initial_focus(initial_focus)
                .child(form)
                .on_close(cx, |this, _window, cx| {
                    this.server_machines.clear_form_secrets();
                    this.server_machines.error = None;
                    this.server_machines.editing_id = None;
                    cx.notify();
                }),
            );
        }

        if self.server_machines.remove_state.is_open() && self.server_machines.remove_id.is_some() {
            let heading =
                format!("{} {} {}", t("Убрать"), server_machines_q(&self.server_machines.remove_name), t("из списка?"));
            let lines = [
                t("Anvil забудет адрес, ключ машины и сохранённый пароль.").to_owned(),
                t("Сама машина и серверы на ней не меняются.").to_owned(),
            ];
            let focus_close = self.server_machines.focus(cx, "remove-close");
            let focus_cancel = self.server_machines.focus(cx, "remove-cancel");
            let focus_confirm = self.server_machines.focus(cx, "remove-confirm");
            root = root.child(
                ConfirmDialog::at(
                    palette,
                    lang,
                    ElementId::from("shell-server-machines-remove"),
                    heading,
                    t("Убрать"),
                    true,
                )
                .state(self.server_machines.remove_state.clone())
                .lines(lines)
                .focus_close(focus_close)
                .focus_cancel(focus_cancel)
                .focus_confirm(focus_confirm)
                .on_confirm(cx, |this, _window, cx| {
                    this.server_machines_remove_confirmed(cx);
                })
                .on_cancel(cx, |this, _window, cx| {
                    this.server_machines.clear_remove();
                    cx.notify();
                })
                .on_close(cx, |this, _window, cx| {
                    this.server_machines.clear_remove();
                    cx.notify();
                }),
            );
        }

        root
    }

    /// Открыт ли хоть один диалог машин (форма или подтверждение уборки).
    pub(super) fn server_machines_open(&self) -> bool {
        self.server_machines.edit_state.is_open() || self.server_machines.remove_state.is_open()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::machine::Seen;
    use anvil_servers::MemoryStore;
    use anvil_servers::secrets::SecretError;

    fn machine(id: &str, name: &str, host: &str) -> Machine {
        Machine { id: id.into(), name: name.into(), host: host.into(), ..Machine::default() }
    }

    /// Хранилище, которое отказывает в записи, — подмена для проверки ветки.
    struct FailingStore;

    impl SecretStore for FailingStore {
        fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
            Ok(None)
        }
        fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
            Err(SecretError::Store("boom".into()))
        }
        fn forget(&self, _key: &str) -> Result<(), SecretError> {
            Ok(())
        }
    }

    #[test]
    fn build_validates_like_the_egui_form() {
        let others = vec![machine("m1", "demo", "203.0.113.7")];
        // Пустой адрес, пробел в адресе, плохой порт и логин — отказ.
        assert!(server_machines_build("", "", "22", "root", LoginKind::Password, "", &others, None).is_err());
        assert!(server_machines_build("a b", "", "22", "root", LoginKind::Password, "", &others, None).is_err());
        assert!(server_machines_build("host", "", "0", "root", LoginKind::Password, "", &others, None).is_err());
        assert!(server_machines_build("host", "", "65536", "root", LoginKind::Password, "", &others, None).is_err());
        assert!(server_machines_build("host", "", "ssh", "root", LoginKind::Password, "", &others, None).is_err());
        assert!(server_machines_build("host", "", "22", "ro ot", LoginKind::Password, "", &others, None).is_err());
        // Пустое название — адрес; дубль чужого названия — отказ, своё — можно.
        let built = server_machines_build("host", "  ", "22", "root", LoginKind::Password, "", &others, None)
            .expect("name falls back to host");
        assert_eq!(built.name, "host");
        assert!(server_machines_build("host", "demo", "22", "root", LoginKind::Password, "", &others, None).is_err());
        assert!(
            server_machines_build("host", "demo", "22", "root", LoginKind::Password, "", &others, Some("m1")).is_ok()
        );
        // Ключ без пути — отказ; пароль и агент пути не требуют.
        assert!(server_machines_build("host", "", "22", "root", LoginKind::Key, " ", &others, None).is_err());
        let keyed = server_machines_build("host", "", "22", "root", LoginKind::Key, " k ", &others, None)
            .expect("key path accepted");
        assert_eq!(keyed.login, Login::Key(PathBuf::from("k")));
        assert_eq!(keyed.port, 22);
        assert_eq!(keyed.user, "root");
    }

    #[test]
    fn apply_keeps_trust_and_cache_only_for_the_same_target() {
        let mut old = machine("m1", "demo", "203.0.113.7");
        old.fingerprint = "SHA256:abc".into();
        old.arch = "x86_64".into();
        old.checked = 42;
        old.modules = vec![Seen { module: "demo".into(), ..Seen::default() }];
        let mut servers = vec![old];

        // Тот же адрес и порт: отпечаток и кэш проверки остаются.
        let same = Machine { host: "203.0.113.7".into(), name: "renamed".into(), ..Machine::default() };
        let stored = server_machines_apply(&mut servers, same, Some("m1"), "fresh");
        assert_eq!(stored.id, "m1");
        assert_eq!(stored.fingerprint, "SHA256:abc");
        assert_eq!(stored.arch, "x86_64");
        assert_eq!(stored.checked, 42);
        assert_eq!(stored.modules.len(), 1);
        assert_eq!(servers.len(), 1);

        // Другой адрес: доверие сброшено, кэш проверки сохранён.
        let moved = Machine { host: "192.0.2.9".into(), ..Machine::default() };
        let stored = server_machines_apply(&mut servers, moved, Some("m1"), "fresh");
        assert_eq!(stored.fingerprint, "", "new host must re-confirm trust");
        assert_eq!(stored.modules.len(), 1);
        assert_eq!(stored.checked, 42);

        // Тот же адрес, другой порт: доверие тоже сброшено.
        let with_fp = Machine { host: "192.0.2.9".into(), fingerprint: "SHA256:xyz".into(), ..Machine::default() };
        server_machines_apply(&mut servers, with_fp, Some("m1"), "fresh");
        let re_ported = Machine { host: "192.0.2.9".into(), port: 2222, ..Machine::default() };
        let stored = server_machines_apply(&mut servers, re_ported, Some("m1"), "fresh");
        assert_eq!(stored.fingerprint, "", "new port must re-confirm trust");
    }

    #[test]
    fn apply_adds_new_and_missing_edit_becomes_new() {
        let mut servers = vec![machine("m1", "demo", "203.0.113.7")];
        let built = machine("", "new", "192.0.2.1");
        let stored = server_machines_apply(&mut servers, built, None, "m-new");
        assert_eq!(stored.id, "m-new");
        assert_eq!(servers.len(), 2);
        assert_eq!(servers[1].id, "m-new");

        // Изменяемая машина пропала из списка — запись добавляется заново.
        let ghost = machine("", "ghost", "192.0.2.2");
        let stored = server_machines_apply(&mut servers, ghost, Some("gone"), "m-ghost");
        assert_eq!(stored.id, "m-ghost");
        assert_eq!(servers.len(), 3);
    }

    #[test]
    fn remove_from_removes_only_the_matching_id() {
        let mut servers = vec![machine("m1", "demo", "203.0.113.7"), machine("m2", "demo", "192.0.2.1")];
        assert!(server_machines_remove_from(&mut servers, "m1"));
        assert_eq!(servers.len(), 1);
        assert_eq!(servers[0].id, "m2", "same name, different id must stay");
        assert!(!server_machines_remove_from(&mut servers, "absent"));
        assert_eq!(servers.len(), 1);
    }

    #[test]
    fn store_secret_writes_keeps_and_forgets() {
        let store = MemoryStore::default();
        // Непустой секрет записывается.
        server_machines_store_secret(&store, "m1", LoginKind::Password, "s3cret").expect("stored");
        assert_eq!(store.machine("m1").expect("readable").as_deref(), Some("s3cret"));
        // Пустой секрет при изменении — «не менять».
        server_machines_store_secret(&store, "m1", LoginKind::Password, "").expect("kept");
        assert_eq!(store.machine("m1").expect("readable").as_deref(), Some("s3cret"));
        // Ключевая фраза пишется тем же путём.
        server_machines_store_secret(&store, "m2", LoginKind::Key, "phrase").expect("stored");
        assert_eq!(store.machine("m2").expect("readable").as_deref(), Some("phrase"));
        // ssh-agent стирает прежний секрет.
        server_machines_store_secret(&store, "m1", LoginKind::Agent, "").expect("forgotten");
        assert_eq!(store.machine("m1").expect("readable"), None);
        // Отказ хранилища возвращается причиной, а не паникой.
        let err = server_machines_store_secret(&FailingStore, "m9", LoginKind::Password, "x")
            .expect_err("failing store must report");
        assert!(err.contains("boom"), "reason without the secret: {err}");
        assert!(!err.contains('x'), "secret must not leak into the reason");
    }

    #[test]
    fn new_ids_are_nonempty_and_distinct() {
        let first = server_machines_new_id();
        let second = server_machines_new_id();
        assert!(first.starts_with('m') && first.len() > 1);
        assert_ne!(first, second);
    }

    #[test]
    fn login_kind_round_trips_through_login() {
        assert_eq!(LoginKind::of(&Login::Password), LoginKind::Password);
        assert_eq!(LoginKind::of(&Login::Key(PathBuf::from("k"))), LoginKind::Key);
        assert_eq!(LoginKind::of(&Login::Agent), LoginKind::Agent);
    }
}
