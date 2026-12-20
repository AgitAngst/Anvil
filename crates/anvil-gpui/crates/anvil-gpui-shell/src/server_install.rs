//! Мастер установки и обновления сервера на машине (этап 8, GPUI): шаг выбора
//! модуля из реестра и форма по его манифесту — все поля (`anvil_servers::Field`):
//! текст, пароль, число, порт, переключатель и выбор одного из списка.
//! Логика та же, что у egui `install_dialog`: значения проверяет
//! `Manifest::form_values`, имя экземпляра — `Manifest::naming`, а порты
//! (только установка, не обновление) ещё до запуска сверяются с портами
//! других экземпляров из кэша машины; занятость на самой машине ядро
//! проверит по SSH и вернёт форму через `Reopen` ([`ShellView::server_install_reopen`]).
//! Запуск — только `server_start` (единственный путь с проверками) и только
//! при `can_edit()`. Значения полей парольного вида живут лишь в памяти
//! состояния, никуда не пишутся и не попадают в ошибки; при закрытии и после
//! успешного запуска тексты очищаются.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::rc::Rc;

use anvil_core::machine::{Machine, Seen};
use anvil_core::servers::Job;
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{
    Button, Dialog, DialogState, EmptyState, ErrorLine, Mono, NavRowOption, NavRows, Note, SectionLabel, Switch,
    TextInput, install_key_guard,
};
use anvil_servers::{FieldKind, Manifest};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Subscription, Window, div, px};

use super::ShellView;

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// «Имя» в кавычках языка окна.
fn server_install_q(name: &str) -> String {
    if anvil_core::i18n::is_english() { format!("\"{name}\"") } else { format!("«{name}»") }
}

/// Состояние мастера установки: живёт в `ShellView` полем `server_install`.
/// Секретов на диск не пишется ничего — тексты полей только в памяти.
#[derive(Default)]
pub(super) struct State {
    /// Диалог мастера и его перехватчики клавиш (guard ставится лениво).
    pub(super) state: DialogState,
    _guard: Option<Subscription>,
    /// Кому ставить: копия записи машины (`server_install_begin`/`reopen`).
    machine: Option<Machine>,
    /// Выбранный модуль (`id` манифеста); `None` — шаг выбора.
    module: Option<String>,
    /// Это обновление уже поставленного сервера, а не первая установка.
    update: bool,
    /// Причина под формой: ошибка проверки, отказавший запуск, занятый порт.
    error: Option<String>,
    /// Сущности текстовых полей по ключу поля (+ `instance`): создаются один
    /// раз на показ, при смене модуля/формы пересоздаются (подписи манифеста).
    fields: HashMap<String, Entity<TextInput>>,
    /// Текущий текст полей по ключу поля; ключ `instance` — имя экземпляра.
    /// Значения парольного вида лежат только здесь и очищаются с закрытием.
    texts: Rc<RefCell<HashMap<String, String>>>,
    /// Ручки фокуса полей и кнопок формы по ключу: создаются один раз.
    dyn_focus: HashMap<String, FocusHandle>,
    /// Ручки фокуса строк шага выбора — по числу модулей.
    module_focus: Vec<FocusHandle>,
}

impl State {
    fn server_install_focus(&mut self, cx: &mut Context<ShellView>, key: &str) -> FocusHandle {
        self.dyn_focus.entry(key.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Перехватчик клавиш диалога — лениво, при первом показе:
    /// `Default` состояния контекста оболочки ещё не имеет.
    fn server_install_ensure_guard(&mut self, cx: &mut Context<ShellView>) {
        if self._guard.is_none() {
            self._guard = Some(install_key_guard(self.state.clone(), cx));
        }
    }

    /// Заполнить тексты полей: данные поверх умолчаний манифеста
    /// (у переключателей — их исходное состояние, у выбора — первый вариант,
    /// если своего значения нет). Имя экземпляра — отдельным ключом.
    fn server_install_seed(&mut self, manifest: Option<&Manifest>, given: &BTreeMap<String, String>, instance: &str) {
        let mut texts = self.texts.borrow_mut();
        texts.clear();
        texts.insert("instance".to_owned(), instance.to_owned());
        if let Some(manifest) = manifest {
            for field in &manifest.form {
                let value =
                    given.get(&field.key).filter(|v| !v.is_empty()).or(field.default.as_ref()).cloned().unwrap_or_else(
                        || match field.kind {
                            FieldKind::Bool => "false".to_owned(),
                            FieldKind::Choice => field.options.first().cloned().unwrap_or_default(),
                            _ => String::new(),
                        },
                    );
                texts.insert(format!("form:{}", field.key), value);
            }
        }
        // Сущности полей подписей прежнего манифеста не несут — пересоздать.
        self.fields.clear();
    }

    /// Закрыть мастер полностью: тексты (и секреты в них) выбрасываются.
    fn server_install_clear(&mut self) {
        self.texts.borrow_mut().clear();
        self.fields.clear();
        self.machine = None;
        self.module = None;
        self.update = false;
        self.error = None;
    }

    /// Текст поля по ключу (пусто, если поля ещё не касались).
    fn server_install_text(&self, key: &str) -> String {
        self.texts.borrow().get(key).cloned().unwrap_or_default()
    }
}

/// Значения формы из текстов мастера: всё, кроме имени экземпляра.
fn server_install_form(texts: &HashMap<String, String>) -> BTreeMap<String, String> {
    texts.iter().filter_map(|(k, v)| k.strip_prefix("form:").map(|key| (key.to_owned(), v.clone()))).collect()
}

/// Проверка формы перед запуском — та же, что у egui и ядра: значения по
/// видам полей, имя экземпляра по правилам манифеста, а при установке ещё и
/// порты против кэша других экземпляров (дубль внутри формы — тоже отказ).
/// Занятость на самой машине здесь не видна: её проверит ядро по SSH и
/// вернёт сюда через `Reopen`. На выходе — нормализованные значения.
fn server_install_validate(
    manifest: &Manifest,
    form: &BTreeMap<String, String>,
    instance: Option<&str>,
    machine: &Machine,
    update: bool,
) -> Result<BTreeMap<String, String>, String> {
    let values = manifest.form_values(form).map_err(|e| e.to_string())?;
    manifest.naming(instance).map_err(|e| e.to_string())?;
    if !update {
        let ports = manifest.form_ports(form).map_err(|e| e.to_string())?;
        if !ports.is_empty() {
            let others = machine.other_ports(&manifest.id, instance);
            anvil_servers::instance::check_ports(&ports, &BTreeSet::new(), &others).map_err(|busy| {
                use anvil_servers::instance::PortHolder;
                match &busy.holder {
                    PortHolder::Machine => format!("{} {}: {}", t("Порт"), busy.port, t("уже занят на этой машине.")),
                    PortHolder::Instance(name) if name.is_empty() => {
                        format!("{} {} — {}.", t("Порт"), busy.port, t("уже занят основным экземпляром"))
                    }
                    PortHolder::Instance(name) => {
                        format!(
                            "{} {} — {} {}.",
                            t("Порт"),
                            busy.port,
                            t("уже занят экземпляром"),
                            server_install_q(name)
                        )
                    }
                    PortHolder::Form => format!("{} {} — {}.", t("Порт"), busy.port, t("указан в форме дважды")),
                }
            })?;
        }
    }
    Ok(values)
}

impl ShellView {
    /// Открыть мастер на машине: без `Seen` — установка с шага выбора модуля,
    /// с `Seen` — обновление этого сервера сразу с его формы.
    pub(super) fn server_install_begin(
        &mut self,
        machine: Machine,
        update: Option<Seen>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit() {
            return;
        }
        self.server_install.server_install_ensure_guard(cx);
        self.server_select(machine.id.clone(), cx);
        self.server_install.machine = Some(machine);
        self.server_install.error = None;
        match &update {
            Some(seen) => {
                self.server_install.update = true;
                self.server_install.module = Some(seen.module.clone());
                let manifest = self.server_manifest(&seen.module);
                let instance = seen.instance.clone().unwrap_or_default();
                self.server_install.server_install_seed(manifest.as_ref(), &BTreeMap::new(), &instance);
            }
            None => {
                self.server_install.update = false;
                self.server_install.module = None;
                self.server_install.server_install_seed(None, &BTreeMap::new(), "");
            }
        }
        self.server_install.state.open(window, cx);
        cx.notify();
    }

    /// Вернуть мастера из задачи с прежними значениями и причиной под формой:
    /// ядро сюда кладёт отказ по занятому порту — владелец правит порт и
    /// запускает снова, не заполняя форму заново.
    pub(super) fn server_install_reopen(
        &mut self,
        reopen: anvil_core::servers::Reopen,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_edit() {
            return;
        }
        let Some(machine) = self.config.servers.iter().find(|m| m.id == reopen.machine).cloned() else {
            return;
        };
        self.server_install.server_install_ensure_guard(cx);
        self.server_select(reopen.machine.clone(), cx);
        self.server_install.machine = Some(machine);
        self.server_install.update = reopen.update;
        self.server_install.module = Some(reopen.module.clone());
        let manifest = self.server_manifest(&reopen.module);
        let instance = reopen.instance.clone().unwrap_or_default();
        self.server_install.server_install_seed(manifest.as_ref(), &reopen.form, &instance);
        self.server_install.error = Some(reopen.message);
        self.server_install.state.open(window, cx);
        cx.notify();
    }

    /// Открыт ли мастер установки (диалог у оркестратора навешен на корень).
    pub(super) fn server_install_open(&self) -> bool {
        self.server_install.state.is_open()
    }

    /// Текстовое поле формы по ключу: создаётся один раз при показе (значение
    /// из текстов мастера), правка обновляет тексты и родителя по вводу.
    #[allow(clippy::too_many_arguments)]
    fn server_install_field(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        key: &str,
        label: &str,
        placeholder: &str,
        mono: bool,
        password: bool,
    ) -> Entity<TextInput> {
        if let Some(field) = self.server_install.fields.get(key) {
            return field.clone();
        }
        let focus = self.server_install.server_install_focus(cx, &format!("field-{key}"));
        let disabled = !self.can_edit();
        let initial = self.server_install.server_install_text(key);
        let texts = Rc::clone(&self.server_install.texts);
        let key_owned = key.to_owned();
        let owner = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, label.to_owned(), focus)
                .element_id(ElementId::from(format!("shell-server-install-field-{key_owned}")))
                .placeholder(placeholder.to_owned())
                .mono(mono)
                .password(password)
                .value(initial)
                .clearable(false)
                .disabled(disabled)
                .on_change(move |value, _window, cx| {
                    texts.borrow_mut().insert(key_owned.clone(), value.to_owned());
                    let _ = owner.update(cx, |_, cx| cx.notify());
                })
        });
        self.server_install.fields.insert(key.to_owned(), field.clone());
        field
    }

    /// Запустить установку/обновление с проверенными значениями: только через
    /// `server_start`; отказ проверки или занятая машина — причина под формой.
    fn server_install_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let (Some(machine), Some(module_id)) =
            (self.server_install.machine.clone(), self.server_install.module.clone())
        else {
            return;
        };
        let Some(manifest) = self.server_manifest(&module_id) else { return };
        let form = server_install_form(&self.server_install.texts.borrow());
        let instance_text = self.server_install.server_install_text("instance");
        let instance = (!instance_text.trim().is_empty()).then(|| instance_text.trim().to_owned());
        match server_install_validate(&manifest, &form, instance.as_deref(), &machine, self.server_install.update) {
            Err(error) => {
                self.server_install.error = Some(error);
            }
            Ok(values) => {
                let job = Job::Deploy {
                    module: manifest.id.clone(),
                    instance,
                    form: values,
                    update: self.server_install.update,
                    allow_unverified: false,
                };
                if !self.server_start(&machine.id, job, cx) {
                    self.server_install.error = Some(t("На машине сейчас идёт другая работа: подождите.").to_owned());
                } else {
                    self.server_tab = 0;
                    self.server_install.state.complete(window, cx);
                    self.server_install.server_install_clear();
                }
            }
        }
        cx.notify();
    }

    /// Тело шага выбора модуля: строки реестра (с учётом «Скрытых модулей»),
    /// значение справа — репозиторий выпуска; пустой реестр — папка манифестов.
    fn server_install_module_list(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let modules: Vec<Manifest> =
            self.servers.registry.modules(self.config.show_hidden_modules).map(|m| m.manifest.clone()).collect();
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_Y));
        if modules.is_empty() {
            body = body.child(
                EmptyState::new(
                    palette,
                    "shell-server-install-empty",
                    t("Модулей нет"),
                    Icon::Package,
                    t("Модулей нет"),
                )
                .text(t(
                    "Модуль — это манифест сервера: положите файл .toml в папку modules рядом с настройками Anvil.",
                )),
            );
            if let Some(config_path) = self.working_path() {
                let folder = config_path.parent().unwrap_or_else(|| Path::new(".")).join("modules");
                body = body.child(Mono::decorative(palette, folder.to_string_lossy().into_owned()));
            }
            return body;
        }
        body = body.child(Note::decorative(
            palette,
            t("Выберите сервер. Файл возьмётся из последнего выпуска на GitHub и проверится по SHA256SUMS."),
        ));
        if self.server_install.module_focus.len() != modules.len() {
            self.server_install.module_focus = (0..modules.len()).map(|_| tab_stop_handle(cx)).collect();
        }
        let rows: Vec<NavRowOption> = modules
            .iter()
            .map(|m| NavRowOption::new(m.name.clone()).value(m.source.repo.clone()).icon(Icon::Server))
            .collect();
        let ids: Vec<String> = modules.iter().map(|m| m.id.clone()).collect();
        body = body.child(
            NavRows::new(palette, "shell-server-install-modules", rows)
                .focus_handles(self.server_install.module_focus.clone())
                .on_activate(cx, move |this, index, _window, cx| {
                    if this.can_edit()
                        && let Some(id) = ids.get(index)
                    {
                        let instance = this.server_install.server_install_text("instance");
                        this.server_install.module = Some(id.clone());
                        this.server_install.error = None;
                        let manifest = this.server_manifest(id);
                        this.server_install.server_install_seed(manifest.as_ref(), &BTreeMap::new(), &instance);
                        cx.notify();
                    }
                }),
        );
        body
    }

    /// Одна строка формы по виду поля манифеста. Возвращает ручки фокуса
    /// строки в порядке дерева — для цикла Tab диалога.
    fn server_install_field_row(
        &mut self,
        palette: Palette,
        cx: &mut Context<Self>,
        field: &anvil_servers::Field,
        editable: bool,
    ) -> (Div, Vec<FocusHandle>) {
        let mut focuses = Vec::new();
        let mut row = div().flex().flex_col().gap(px(sizes::GAP_Y));
        match field.kind {
            FieldKind::Bool => {
                let value = self.server_install.server_install_text(&format!("form:{}", field.key));
                let on = matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "on" | "yes" | "1");
                let focus = self.server_install.server_install_focus(cx, &format!("switch-{}", field.key));
                let key = format!("form:{}", field.key);
                row = row.child(
                    Switch::at(
                        palette,
                        ElementId::from(format!("shell-server-install-switch-{}", field.key)),
                        field.label.clone(),
                        on,
                    )
                    .disabled(!editable)
                    .focus(focus.clone())
                    .on_click(cx, move |this, _window, cx| {
                        if !this.can_edit() {
                            return;
                        }
                        let current = this.server_install.server_install_text(&key);
                        let next = !matches!(current.trim().to_ascii_lowercase().as_str(), "true" | "on" | "yes" | "1");
                        this.server_install
                            .texts
                            .borrow_mut()
                            .insert(key.clone(), if next { "true".to_owned() } else { "false".to_owned() });
                        this.server_install.error = None;
                        cx.notify();
                    }),
                );
                focuses.push(focus);
            }
            FieldKind::Choice => {
                row = row.child(SectionLabel::decorative(palette, field.label.clone()));
                let current = self.server_install.server_install_text(&format!("form:{}", field.key));
                let mut options_row = div().flex().flex_row().flex_wrap().gap(px(sizes::GAP_X));
                for (index, option) in field.options.iter().enumerate() {
                    let focus = self.server_install.server_install_focus(cx, &format!("choice-{}-{index}", field.key));
                    let id = ElementId::from(format!("shell-server-install-choice-{}-{index}", field.key));
                    let selected = current == *option || (current.is_empty() && index == 0);
                    let button = if selected {
                        Button::primary_at(palette, id, option.clone())
                    } else {
                        Button::secondary_at(palette, id, option.clone())
                    };
                    let key = format!("form:{}", field.key);
                    let chosen = option.clone();
                    options_row = options_row.child(button.disabled(!editable).focus(focus.clone()).on_click(
                        cx,
                        move |this, _window, cx| {
                            if this.can_edit() {
                                this.server_install.texts.borrow_mut().insert(key.clone(), chosen.clone());
                                this.server_install.error = None;
                                cx.notify();
                            }
                        },
                    ));
                    focuses.push(focus);
                }
                row = row.child(options_row);
            }
            kind => {
                row = row.child(SectionLabel::decorative(palette, field.label.clone()));
                // Подсказку-умолчание парольному полю не показываем: в egui она
                // была hint-текстом, здесь значение поля и так видно на экране.
                let placeholder =
                    if kind == FieldKind::Password { String::new() } else { field.default.clone().unwrap_or_default() };
                let mono = matches!(kind, FieldKind::Number | FieldKind::Port);
                let entity = self.server_install_field(
                    palette,
                    cx,
                    &format!("form:{}", field.key),
                    &field.label,
                    &placeholder,
                    mono,
                    kind == FieldKind::Password,
                );
                row = row.child(entity);
                focuses.push(self.server_install.server_install_focus(cx, &format!("field-form:{}", field.key)));
            }
        }
        (row, focuses)
    }

    /// Диалог мастера поверх корня: шаг выбора модуля или форма манифеста.
    pub(super) fn server_install_overlay(
        &mut self,
        root: Div,
        palette: Palette,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.server_install_open() {
            return root;
        }
        let lang = self.lang();
        let editable = self.can_edit();
        self.server_install.server_install_ensure_guard(cx);
        let chosen = self.server_install.module.clone().and_then(|id| self.server_manifest(&id));
        let title = match (&chosen, self.server_install.update) {
            (Some(m), true) => format!("{} {}", t("Обновить"), server_install_q(&m.name)),
            (Some(m), false) => format!("{} {}", t("Поставить"), server_install_q(&m.name)),
            (None, _) => {
                let name = self.server_install.machine.as_ref().map_or_else(String::new, |m| m.name.clone());
                format!("{} {}", t("Поставить сервер на"), server_install_q(&name))
            }
        };

        let mut cycle: Vec<FocusHandle> = Vec::new();
        let initial_focus;
        let body: Div = match &chosen {
            None => {
                // Список сначала: ручки строк появляются при его построении.
                let body = self.server_install_module_list(palette, cx);
                cycle.extend(self.server_install.module_focus.iter().cloned());
                initial_focus = self.server_install.module_focus.first().cloned();
                body
            }
            Some(manifest) => {
                let manifest = manifest.clone();
                let mut form = div().flex().flex_col().gap(px(sizes::GAP_Y));
                let mut first_focus: Option<FocusHandle> = None;
                if manifest.instances && !self.server_install.update {
                    form = form.child(SectionLabel::decorative(palette, t("Имя экземпляра")));
                    let entity = self.server_install_field(
                        palette,
                        cx,
                        "instance",
                        t("Имя экземпляра"),
                        t("основной — оставьте пустым"),
                        false,
                        false,
                    );
                    form = form.child(entity);
                    form = form.child(Note::decorative(
                        palette,
                        t("У каждого экземпляра своя служба, пользователь, папка данных и порты. Строчные латинские буквы, цифры и дефис."),
                    ));
                    let focus = self.server_install.server_install_focus(cx, "field-instance");
                    first_focus = Some(focus.clone());
                    cycle.push(focus);
                }
                if self.server_install.update {
                    form = form.child(Note::decorative(
                        palette,
                        t("Поставит последний выпуск поверх; значения ниже нужны, только если сервер их спрашивает."),
                    ));
                }
                for field in &manifest.form {
                    let (row, focuses) = self.server_install_field_row(palette, cx, field, editable);
                    if first_focus.is_none() {
                        first_focus = focuses.first().cloned();
                    }
                    cycle.extend(focuses);
                    form = form.child(row);
                }
                if let Some(error) = &self.server_install.error {
                    form = form.child(ErrorLine::new(palette, "shell-server-install-error", error.clone()));
                }
                let submit_focus = self.server_install.server_install_focus(cx, "submit");
                let submit_label =
                    if self.server_install.update { t("Обновить") } else { t("Поставить") };
                let mut buttons = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                buttons = buttons.child(
                    Button::primary(palette, "shell-server-install-submit", submit_label)
                        .disabled(!editable)
                        .focus(submit_focus.clone())
                        .on_click(cx, |this, window, cx| this.server_install_submit(window, cx)),
                );
                cycle.push(submit_focus);
                if !self.server_install.update {
                    let back_focus = self.server_install.server_install_focus(cx, "back");
                    buttons = buttons.child(
                        Button::ghost(palette, "shell-server-install-back", t("Назад"))
                            .disabled(!editable)
                            .focus(back_focus.clone())
                            .on_click(cx, |this, _window, cx| {
                                if this.can_edit() {
                                    this.server_install.module = None;
                                    this.server_install.error = None;
                                    cx.notify();
                                }
                            }),
                    );
                    cycle.push(back_focus);
                }
                form = form.child(buttons);
                initial_focus = first_focus;
                form
            }
        };

        let close_focus = self.server_install.server_install_focus(cx, "close");
        root.child(
            Dialog::new(palette, lang, "shell-server-install", t("Установка сервера"), 560.0)
                .state(self.server_install.state.clone())
                .title(title)
                .focus_close(close_focus)
                .focus_cycle(cycle)
                .initial_focus(initial_focus.unwrap_or_else(|| self.server_install.server_install_focus(cx, "close")))
                .child(body)
                .on_close(cx, |this, _window, cx| {
                    this.server_install.server_install_clear();
                    cx.notify();
                }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"
id = "example"
name = "Пример"
instances = true
service = "example"
binary = "/opt/example/example-server"

[source]
repo = "octo/example"
assets = { x86_64 = "example-server", aarch64 = "example-server-arm64" }

[ports]
tcp = [8740]

[commands]
install = "{bin} install {args}"
status = "{bin} status --json"

[[form]]
key = "port"
label = "Порт"
kind = "port"
default = 8740
arg = "--port {value}"

[[form]]
key = "port2"
label = "Второй порт"
kind = "port"
arg = "--port2 {value}"

[[form]]
key = "token"
label = "Токен"
kind = "password"
required = true
arg = "--token {value}"

[[form]]
key = "tls"
label = "TLS"
kind = "bool"
default = true
arg = "--tls"

[[form]]
key = "mode"
label = "Режим"
kind = "choice"
options = ["fast", "safe"]
default = "safe"
arg = "--mode {value}"
"#;

    fn machine_with_family_port() -> Machine {
        let mut machine = Machine::default();
        machine.modules.push(Seen {
            module: "example".into(),
            instance: Some("family".into()),
            ports: vec![9001],
            ..Seen::default()
        });
        machine
    }

    fn form(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect()
    }

    #[test]
    fn seed_fills_defaults_and_given_values() {
        let manifest = Manifest::parse(MANIFEST).unwrap();
        let mut state = State::default();
        state.server_install_seed(Some(&manifest), &form(&[("port", "9002"), ("token", "s3cr3t")]), "family");
        assert_eq!(state.server_install_text("instance"), "family");
        assert_eq!(state.server_install_text("form:port"), "9002");
        assert_eq!(state.server_install_text("form:token"), "s3cr3t");
        assert_eq!(state.server_install_text("form:tls"), "true");
        assert_eq!(state.server_install_text("form:mode"), "safe");
        assert_eq!(state.server_install_text("form:port2"), "");
        state.texts.borrow_mut().insert("form:instance".into(), "separate".into());
        assert_eq!(server_install_form(&state.texts.borrow())["instance"], "separate");
        assert_eq!(state.server_install_text("instance"), "family");
        // Секреты не переживают закрытия мастера.
        state.machine = Some(Machine::default());
        state.module = Some("example".into());
        state.server_install_clear();
        assert!(state.server_install_text("form:token").is_empty());
        assert!(state.machine.is_none() && state.module.is_none());
    }

    #[test]
    fn validate_accepts_free_port_and_other_instance() {
        let manifest = Manifest::parse(MANIFEST).unwrap();
        let machine = machine_with_family_port();
        let values = form(&[("port", "8740"), ("token", "s3cr3t")]);
        let out = server_install_validate(&manifest, &values, Some("other"), &machine, false).unwrap();
        assert_eq!(out.get("port").map(String::as_str), Some("8740"));
        assert_eq!(out.get("tls").map(String::as_str), Some("true"));
    }

    #[test]
    fn validate_rejects_other_instance_port_duplicate_and_bad_instance() {
        let manifest = Manifest::parse(MANIFEST).unwrap();
        let machine = machine_with_family_port();
        // Порт чужого экземпляра из кэша машины.
        let values = form(&[("port", "9001"), ("token", "s3cr3t")]);
        let err = server_install_validate(&manifest, &values, Some("other"), &machine, false).unwrap_err();
        assert!(err.contains("9001") && err.contains("family"), "{err}");
        // Тот же порт дважды в форме.
        let values = form(&[("port", "8740"), ("port2", "8740"), ("token", "s3cr3t")]);
        let err = server_install_validate(&manifest, &values, None, &machine, false).unwrap_err();
        assert!(err.contains("8740"), "{err}");
        // Плохое имя экземпляра.
        let values = form(&[("port", "8740"), ("token", "s3cr3t")]);
        assert!(server_install_validate(&manifest, &values, Some("Bad Name"), &machine, false).is_err());
        // Обновление портов не сверяет: чужой порт проходит.
        let values = form(&[("port", "9001"), ("token", "s3cr3t")]);
        assert!(server_install_validate(&manifest, &values, Some("other"), &machine, true).is_ok());
    }

    #[test]
    fn validate_rejects_bad_field_without_leaking_password() {
        let manifest = Manifest::parse(MANIFEST).unwrap();
        let machine = Machine::default();
        // Без обязательного пароля — отказ по имени поля, значение не нужно.
        let err = server_install_validate(&manifest, &form(&[("port", "8740")]), None, &machine, false).unwrap_err();
        assert!(err.contains("Токен"), "{err}");
        // Битый порт назван, секрет в ошибку не попал.
        let values = form(&[("port", "0"), ("token", "s3cr3t-value")]);
        let err = server_install_validate(&manifest, &values, None, &machine, false).unwrap_err();
        assert!(!err.contains("s3cr3t-value"), "{err}");
    }
}
