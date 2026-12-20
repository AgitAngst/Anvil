//! Экран настроек GPUI (задача 5.4 OpenSpec `migrate-anvil-desktop`): те же
//! секции, что egui (`crates/anvil/src/ui/settings.rs`), вкладками «Общее»,
//! «Пульт», «Запуск», «Движки», «Кузница». Кнопки «Сохранить» нет: каждое
//! изменение правит `self.config`, зовёт `save_settings`, а при отказе записи
//! возвращает прежнее значение; корни после успешной записи пересканируются
//! (`refresh_all`), выбор профиля и списки Пульта — пересчитываются
//! (`refresh_deck`). Тема и язык здесь дублируют шапку окна (там они тоже
//! живут и сохраняются через `set_theme`/`set_lang` самого вида).
//!
//! Системные функции, которых у GPUI-оболочки ещё нет (открытие папок,
//! файл слов), показаны
//! отключёнными со строкой-пояснением рядом: недоступное честно подписано,
//! а не притворяется рабочим. Трей, глобальное сочетание и уведомления
//! подключены в этапе 9: переключатель трея зависит от
//! `desktop_tray_ready()`, поле сочетания с записью и состоянием
//! регистрации живёт в `desktop_settings.rs`, флаги уведомлений пишутся
//! в конфиг и читаются модулем уведомлений. Автозапуск (11.1) включается
//! только при `can_edit()` и рабочем файле, совпадающем со стандартным
//! `anvil_core::config::path()`; запись всегда «текущий exe --tray», без
//! пользовательского `--working`. Когда `can_edit()` ложен (демо без
//! `--config`, файл недоступен
//! для записи), все сохраняющие элементы отключены и экран это говорит
//! заметкой сверху, а не молча игнорирует нажатия.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use anvil_core::config::{Config, OpenOn, Output};
use anvil_core::deck::{Group, Kind, chosen, numbered, profiles};
use anvil_gpui::a11y::tab_stop_handle;
use anvil_gpui::choice::{Segmented, SegmentedOption, TabOption, Tabs};
use anvil_gpui::icons::Icon;
use anvil_gpui::palette::Palette;
use anvil_gpui::sizes;
use anvil_gpui::{Button, Dot, FieldRow, IconButton, Mono, Note, SectionLabel, Switch, TextInput, Title, Tone};
use anvil_gpui::{Lang as GpuiLang, ThemeChoice as GpuiTheme};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, Entity, FocusHandle, Window, div, px};

use super::{ShellMode, ShellView, col, lang_core, lang_gpui, project_label, theme_core, theme_gpui};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Вкладки экрана в том же порядке, что диалог egui-настроек.
const SETTINGS_TABS: [&str; 5] = ["Общее", "Пульт", "Запуск", "Движки", "Кузница"];

/// Заголовок раздела вкладки (подпись набора, как `section_label` в egui).
fn section(palette: Palette, id: &'static str, label: &'static str) -> SectionLabel {
    SectionLabel::new(palette, id, t(label))
}

/// Палевое поле строки пути/списка: подложка `raised`, скругление контроля,
/// моноширинный текст слева, действие справа (как `path_row` в egui).
fn path_row(palette: Palette, text: impl Into<gpui::SharedString>, trailing: Div) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(sizes::GAP_X))
        .w_full()
        .rounded(px(sizes::RADIUS_CONTROL))
        .bg(col(palette.raised))
        .px(px(10.0))
        .py(px(sizes::GAP_Y))
        .child(div().flex_1().min_w(px(0.0)).child(Mono::decorative(palette, text)))
        .child(trailing)
}

/// Включить вид проекта по маркерам папки (как `App::enable_kind_of` в egui):
/// папку только что добавили к корням — проекты в ней должны находиться.
fn enable_kind_of(config: &mut Config, dir: &Path) {
    let want = if dir.join("Cargo.toml").exists() {
        Some("rust")
    } else if dir.join("project.godot").exists() {
        Some("godot")
    } else if dir.join("ProjectSettings").join("ProjectVersion.txt").is_file() {
        Some("unity")
    } else {
        None
    };
    if let Some(kind) = want
        && !config.kinds.iter().any(|k| k.eq_ignore_ascii_case(kind))
    {
        config.kinds.push(kind.to_owned());
    }
}

/// Имя записи автозапуска текущего пользователя — как у egui (`autostart.rs`).
const AUTOSTART_NAME: &str = "Anvil";
/// Единственный флаг записи автозапуска: запуск сразу в трей, без `--working`.
const AUTOSTART_FLAG: &str = "--tray";

/// Автозапуск: чтение состояния и запись. Настоящее хранилище — реестр
/// Windows через `anvil_platform::Autostart`; подменяется в тестах.
trait AutostartStore {
    fn enabled(&self) -> Option<bool>;
    fn set(&self, on: bool) -> Result<(), String>;
}

/// Настоящий автозапуск: запись «текущий exe --tray» (в штатной сборке exe —
/// `anvil.exe`), имя и флаг задаёт приложение, не конфигурация пользователя.
struct SystemAutostart;

impl AutostartStore for SystemAutostart {
    fn enabled(&self) -> Option<bool> {
        anvil_platform::Autostart::new(AUTOSTART_NAME, AUTOSTART_FLAG).enabled()
    }

    fn set(&self, on: bool) -> Result<(), String> {
        anvil_platform::Autostart::new(AUTOSTART_NAME, AUTOSTART_FLAG).set(on)
    }
}

/// Ключ сравнения пути профиля: абсолютный, свёрнуты `.`/`..`, слеши едины,
/// регистр и префикс `\\?\` не различают пути одного файла.
fn autostart_profile_key(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = if let Some(rest) = text.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else if let Some(rest) = text.strip_prefix("//?/") {
        rest.to_owned()
    } else {
        text
    };
    let absolute = PathBuf::from(&text);
    let absolute =
        if absolute.is_absolute() { absolute } else { std::env::current_dir().unwrap_or_default().join(absolute) };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            component => normalized.push(component.as_os_str()),
        }
    }
    normalized.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Рабочий файл — именно стандартный (`anvil_core::config::path()`), а не
/// пользовательский `--working`: запись автозапуска не содержит пути профиля,
/// поэтому с чужим файлом переключатель врал бы о том, что запустится.
fn autostart_standard_profile(working: Option<&Path>, standard: &Path) -> bool {
    working.is_some_and(|path| autostart_profile_key(path) == autostart_profile_key(standard))
}

/// Состояние автозапуска из кэша вида; реестр читается один раз при первом
/// показе секции, а не каждый кадр. `None` у платформы — не поддерживается.
fn autostart_cached_state(cached: &mut Option<bool>, store: &dyn AutostartStore) -> bool {
    if cached.is_none() {
        *cached = Some(store.enabled().unwrap_or(false));
    }
    cached.unwrap_or(false)
}

/// Включить/выключить автозапуск: только с правом записи и стандартным
/// профилем; при отказе хранилище не трогается вовсе.
fn autostart_set(store: &dyn AutostartStore, can_edit: bool, standard_profile: bool, on: bool) -> Result<bool, String> {
    if !can_edit {
        return Err("settings are read-only".to_owned());
    }
    if !standard_profile {
        return Err("autostart requires the standard profile".to_owned());
    }
    store.set(on).map_err(|_| "autostart update failed".to_owned())?;
    Ok(on)
}

impl ShellView {
    /// Экран настроек: заголовок, вкладки и тело выбранной секции.
    pub(crate) fn settings_content(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut page = Self::page_base(palette).child(Title::decorative(palette, t("Настройки"))).child(
            Tabs::new(
                palette,
                "shell-settings-tabs",
                t("Разделы настроек"),
                SETTINGS_TABS.iter().map(|key| TabOption::new(t(key))).collect(),
                self.settings_tab,
            )
            .focus_handles(self.focus_settings_tabs.clone())
            .on_select(cx, |this, index, _window, cx| {
                if index == this.settings_tab {
                    return;
                }
                // Псевдонимы уходят в конфиг при смене вкладки, как `flush`
                // в egui при уходе с вкладки «Пульт» (не на каждую букву).
                this.settings_flush_aliases(cx);
                this.settings_tab = index;
                this.discard_token_input();
                cx.notify();
            }),
        );
        if !editable {
            page = page.child(Note::decorative(
                palette,
                t("Настройки сейчас нельзя менять: оболочка работает без сохранения (демо или файл настроек недоступен для записи)."),
            ));
        }
        let body = match self.settings_tab {
            0 => self.settings_general(palette, window, cx),
            1 => self.settings_deck(palette, window, cx),
            2 => self.settings_launch(palette, cx),
            3 => self.settings_engines(palette, cx),
            _ => self.settings_forge(palette, cx).child(self.server_settings(palette, window, cx)),
        };
        page.text_color(col(palette.text)).child(body)
    }

    /// Ручка фокуса строки списка по стабильному ключу: создаётся один раз
    /// и кэшируется — новая ручка каждый кадр теряла бы место в Tab.
    fn settings_focus(&mut self, cx: &mut Context<Self>, id: &str) -> FocusHandle {
        self.settings_dyn_focus.entry(id.to_owned()).or_insert_with(|| tab_stop_handle(cx)).clone()
    }

    /// Переключатель секции: новое значение отдаётся `apply`, который правит
    /// конфиг и откатывает при отказе записи.
    #[allow(clippy::too_many_arguments)]
    fn settings_switch(
        &self,
        palette: Palette,
        id: &'static str,
        name: &'static str,
        value: bool,
        focus: FocusHandle,
        disabled: bool,
        cx: &mut Context<Self>,
        apply: impl Fn(&mut ShellView, bool, &mut Context<ShellView>) + 'static,
    ) -> Switch {
        Switch::new(palette, id, t(name), value).disabled(disabled).focus(focus).on_click(
            cx,
            move |this, _window, cx| {
                apply(this, !value, cx);
                cx.notify();
            },
        )
    }

    /// Применить набранные псевдонимы в конфиг и сохранить (если изменились).
    /// Поле пишет текст в общий холдер (`settings_alias_texts`), сюда он
    /// попадает при уходе с вкладки Пульта, смене экрана и действиях строк.
    pub(crate) fn settings_flush_aliases(&mut self, cx: &mut Context<Self>) {
        if self.settings_alias_texts.borrow().is_empty() {
            return;
        }
        let texts = self.settings_alias_texts.borrow().clone();
        let backup = self.config.deck.aliases.clone();
        let mut changed = false;
        for (key, text) in &texts {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                changed |= self.config.deck.aliases.remove(key).is_some();
            } else if self.config.deck.aliases.get(key).map(String::as_str) != Some(trimmed) {
                changed = true;
                self.config.deck.aliases.insert(key.clone(), trimmed.to_owned());
            }
        }
        if changed && !self.save_settings(cx) {
            self.config.deck.aliases = backup;
        }
    }

    /// Поле псевдонима закреплённого предмета: сущность создаётся один раз
    /// на ключ предмета и кэшируется; текст в конфиг применяет
    /// [`Self::settings_flush_aliases`], а не `on_change` — иначе сохранение
    /// на диске шло бы на каждую букву.
    fn settings_alias_field(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
        item_key: &str,
        current: &str,
    ) -> Entity<TextInput> {
        if let Some(field) = self.settings_alias_fields.get(item_key) {
            return field.clone();
        }
        let disabled = !self.can_edit();
        let focus = tab_stop_handle(cx);
        let texts = Rc::clone(&self.settings_alias_texts);
        let key = item_key.to_owned();
        let id = format!("shell-settings-alias-{item_key}");
        let field = cx.new(|_cx| {
            TextInput::new(palette, t("псевдоним"), focus)
                .element_id(ElementId::from(id))
                .placeholder(t("псевдоним"))
                .mono(true)
                .clearable(false)
                .disabled(disabled)
                .on_change(move |value, _window, _cx| {
                    texts.borrow_mut().insert(key.clone(), value.to_owned());
                })
        });
        field.update(cx, |field, cx| field.set_value(current, window, cx));
        self.settings_alias_texts.borrow_mut().entry(item_key.to_owned()).or_insert_with(|| current.to_owned());
        self.settings_alias_fields.insert(item_key.to_owned(), field.clone());
        field
    }

    pub(super) fn discard_token_input(&mut self) {
        // Убираем также историю отмены ввода. set_value вызвал бы on_change повторно.
        self.settings_token_field = None;
        self.settings_token_text.borrow_mut().clear();
        self.settings_token_own = None;
        self.settings_token_help = false;
    }

    /// Поле своего токена GitHub (секция «Кузница»): создаётся один раз при
    /// первом показе — тогда `can_edit()` уже известен, — текст с маской
    /// (`password`), значение уходит только в холдер поля; без права менять
    /// настройки поле отключено сразу при создании.
    fn settings_token_input(&mut self, palette: Palette, cx: &mut Context<Self>) -> Entity<TextInput> {
        if let Some(field) = &self.settings_token_field {
            return field.clone();
        }
        let disabled = !self.can_edit() || !cfg!(windows);
        let focus = tab_stop_handle(cx);
        let texts = Rc::clone(&self.settings_token_text);
        let owner = cx.entity().downgrade();
        let field = cx.new(|_cx| {
            TextInput::new(palette, t("Токен GitHub"), focus)
                .element_id(ElementId::from("shell-settings-token"))
                .placeholder(t("Токен: github_pat_…"))
                .password(true)
                .mono(true)
                .clearable(false)
                .disabled(disabled)
                .on_change(move |value, _window, cx| {
                    *texts.borrow_mut() = value.to_owned();
                    // От доступности «Сохранить» зависит рендер строки токена.
                    let _ = owner.update(cx, |_, cx| cx.notify());
                })
        });
        self.settings_token_field = Some(field.clone());
        field
    }

    /// Добавить папку с проектами: системный выбор папки, дедуп по тому же
    /// правилу папок, вид проекта включается, запись, перескан.
    fn settings_add_root(&mut self, cx: &mut Context<Self>) {
        if !self.can_edit() {
            return;
        }
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("Папка с проектами").into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(dir) = paths.into_iter().next() else { return };
            let _ = this.update(cx, |this, cx| {
                if this.config.roots.iter().any(|r| anvil_core::source::same_dir(r, &dir)) {
                    return;
                }
                enable_kind_of(&mut this.config, &dir);
                this.config.roots.push(dir);
                if this.save_settings(cx) {
                    this.refresh_all(cx);
                }
            });
        })
        .detach();
    }

    // ─── Общее: оформление (тема/язык — те же, что в шапке) и обновления ───

    fn settings_general(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));
        body = body.child(section(palette, "shell-settings-appearance", t("Оформление")));
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-theme", t("Тема")).child(
                Segmented::new(
                    palette,
                    "shell-settings-theme",
                    t("Тема"),
                    vec![
                        SegmentedOption::new(GpuiTheme::System, t("Система")).icon(Icon::Monitor).disabled(!editable),
                        SegmentedOption::new(GpuiTheme::Light, t("Светлая")).icon(Icon::Sun).disabled(!editable),
                        SegmentedOption::new(GpuiTheme::Dark, t("Тёмная")).icon(Icon::Moon).disabled(!editable),
                    ],
                    theme_gpui(self.config.common.theme),
                )
                .focus_handles(self.focus_set_theme.clone())
                .on_change(cx, |this, choice, window, cx| this.set_theme(theme_core(choice), window, cx)),
            ),
        );
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-lang", t("Язык")).child(
                Segmented::new(
                    palette,
                    "shell-settings-lang",
                    t("Язык"),
                    vec![
                        SegmentedOption::new(GpuiLang::Ru, GpuiLang::Ru.native_name()).disabled(!editable),
                        SegmentedOption::new(GpuiLang::En, GpuiLang::En.native_name()).disabled(!editable),
                    ],
                    lang_gpui(self.config.common.language),
                )
                .focus_handles(self.focus_set_lang.clone())
                .on_change(cx, |this, lang, window, cx| this.set_lang(lang_core(lang), window, cx)),
            ),
        );
        body = body.child(section(palette, "shell-settings-updates", "Обновления"));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-check-updates",
            t("Проверять при запуске"),
            self.config.common.check_updates,
            self.focus_check_updates.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.common.check_updates;
                this.config.common.check_updates = on;
                if !this.save_settings(cx) {
                    this.config.common.check_updates = old;
                }
            },
        ));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-prerelease",
            t("Предлагать пред-выпуски"),
            self.config.common.prerelease,
            self.focus_prerelease.clone(),
            !editable || !self.config.common.check_updates,
            cx,
            |this, on, cx| {
                let old = this.config.common.prerelease;
                this.config.common.prerelease = on;
                if !this.save_settings(cx) {
                    this.config.common.prerelease = old;
                }
            },
        ));
        body = body.child(Note::decorative(
            palette,
            t("Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет."),
        ));
        // Панель проверки и установки обновлений (модуль `desktop_update`):
        // состояние, ход и действия по фазе — там, флаги выше — только в конфиге.
        body = body.child(self.desktop_update_panel(palette, window, cx));
        body
    }

    // ─── Пульт: закреплённое, профили предметов, убранное ───

    fn settings_deck(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));

        // Закреплённое: строки в порядке Пульта (нумерация Alt+1…9 — как у
        // Пульта и палитры), закреплённое вне Пульта — в конце без номера.
        body = body.child(section(palette, "shell-settings-pinned", "Закреплённое"));
        if self.config.deck.pinned.is_empty() {
            body = body.child(Note::decorative(
                palette,
                t("Ничего не закреплено — закрепить можно в меню строки Пульта (Ctrl+P)."),
            ));
        } else {
            body = body.child(Note::decorative(
                palette,
                t("Alt+1…9 в быстром запуске и на Пульте — по этому порядку. Псевдоним: набрать его точно — предмет первым."),
            ));
            struct PinnedRow {
                key: String,
                name: String,
                group: Option<Group>,
            }
            let mut rows: Vec<PinnedRow> = numbered(&self.items, &self.config.deck)
                .iter()
                .map(|item| PinnedRow { key: item.key.clone(), name: item.name.clone(), group: Some(item.group) })
                .collect();
            for key in self.config.deck.pinned.clone() {
                if !rows.iter().any(|r| r.key == key) {
                    rows.push(PinnedRow { key: key.clone(), name: key.clone(), group: None });
                }
            }
            for (n, row) in rows.iter().enumerate() {
                let on_deck = row.group.is_some();
                // Сосед — только в той же группе на Пульте: группы идут в своём порядке.
                let same = |other: Option<&PinnedRow>| other.is_some_and(|o| on_deck && o.group == row.group);
                let up_on = same(n.checked_sub(1).and_then(|i| rows.get(i)));
                let down_on = same(rows.get(n + 1));
                let keys = if on_deck && n < 9 { format!("Alt+{}", n + 1) } else { String::new() };

                let mut line = div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(div().w(px(48.0)).flex_none().child(Mono::decorative(palette, keys)))
                    .child(div().flex_1().min_w(px(0.0)).child(if on_deck {
                        div().child(row.name.clone())
                    } else {
                        div().child(Mono::decorative(palette, row.name.clone()))
                    }));
                if on_deck {
                    let alias = self.config.deck.aliases.get(&row.key).cloned().unwrap_or_default();
                    let field = self.settings_alias_field(palette, window, cx, &row.key, &alias);
                    line = line.child(div().w(px(140.0)).flex_none().child(field));
                }
                let row_key = row.key.clone();
                let up_key = n.checked_sub(1).and_then(|i| rows.get(i)).filter(|_| up_on).map(|o| o.key.clone());
                let down_key = rows.get(n + 1).filter(|_| down_on).map(|o| o.key.clone());
                let focus_for = |this: &mut ShellView, cx: &mut Context<ShellView>, suffix: &str| {
                    this.settings_focus(cx, &format!("pinned:{suffix}:{}", row_key))
                };
                line = line
                    .child(
                        IconButton::at(
                            palette,
                            ElementId::named_usize("shell-settings-pinned-up", n),
                            Icon::ChevronUp,
                            t("Выше"),
                        )
                        .disabled(!editable || !up_on)
                        .focus(focus_for(self, cx, "up"))
                        .on_click(cx, {
                            let row_key = row_key.clone();
                            move |this, _window, cx| {
                                this.settings_flush_aliases(cx);
                                let Some(other) = up_key.clone() else { return };
                                let pos = |keys: &[String], k: &str| keys.iter().position(|x| x == k);
                                let keys = this.config.deck.pinned.clone();
                                let (a, b) = (pos(&keys, &row_key), pos(&keys, &other));
                                if let (Some(a), Some(b)) = (a, b) {
                                    this.config.deck.pinned.swap(a, b);
                                    if this.save_settings(cx) {
                                        this.refresh_deck(cx);
                                    }
                                }
                            }
                        }),
                    )
                    .child(
                        IconButton::at(
                            palette,
                            ElementId::named_usize("shell-settings-pinned-down", n),
                            Icon::ArrowDown,
                            t("Ниже"),
                        )
                        .disabled(!editable || !down_on)
                        .focus(focus_for(self, cx, "down"))
                        .on_click(cx, {
                            let row_key = row_key.clone();
                            move |this, _window, cx| {
                                this.settings_flush_aliases(cx);
                                let Some(other) = down_key.clone() else { return };
                                let pos = |keys: &[String], k: &str| keys.iter().position(|x| x == k);
                                let keys = this.config.deck.pinned.clone();
                                if let (Some(a), Some(b)) = (pos(&keys, &row_key), pos(&keys, &other)) {
                                    this.config.deck.pinned.swap(a, b);
                                    if this.save_settings(cx) {
                                        this.refresh_deck(cx);
                                    }
                                }
                            }
                        }),
                    )
                    .child(
                        IconButton::at(
                            palette,
                            ElementId::named_usize("shell-settings-pinned-unpin", n),
                            Icon::Close,
                            t("Открепить"),
                        )
                        .disabled(!editable)
                        .focus(focus_for(self, cx, "unpin"))
                        .on_click(cx, {
                            let row_key = row_key.clone();
                            move |this, _window, cx| {
                                this.settings_flush_aliases(cx);
                                let pinned_backup = this.config.deck.pinned.clone();
                                let alias_backup = this.config.deck.aliases.get(&row_key).cloned();
                                this.config.deck.pinned.retain(|k| *k != row_key);
                                this.config.deck.aliases.remove(&row_key);
                                this.settings_alias_fields.remove(&row_key);
                                this.settings_alias_texts.borrow_mut().remove(&row_key);
                                if this.save_settings(cx) {
                                    this.refresh_deck(cx);
                                } else {
                                    this.config.deck.pinned = pinned_backup;
                                    if let Some(alias) = alias_backup {
                                        this.config.deck.aliases.insert(row_key.clone(), alias);
                                    }
                                }
                            }
                        }),
                    );
                if !on_deck {
                    line = line.child(Note::decorative(palette, t("не на Пульте")));
                }
                body = body.child(
                    div()
                        .rounded(px(sizes::RADIUS_CONTROL))
                        .bg(col(palette.raised))
                        .px(px(10.0))
                        .py(px(sizes::GAP_Y))
                        .child(line),
                );
            }
        }

        // Профили предметов: выбор того профиля, с которым Пульт запускает
        // предмет (пустой — встроенный «обычный»). Показываются предметы,
        // у которых выбор вообще есть.
        body = body.child(section(palette, "shell-settings-profiles", "Профили"));
        struct ProfileRow {
            key: String,
            name: String,
            options: Vec<(String, String)>,
            selected: String,
        }
        let mut profile_rows: Vec<ProfileRow> = Vec::new();
        for item in &self.items {
            let presets = self.config.project(&item.project).presets;
            let list = profiles(item, &presets, false);
            if list.len() < 2 {
                continue;
            }
            let selected = chosen(&list, self.config.deck.profile.get(&item.key).map(String::as_str)).name.clone();
            profile_rows.push(ProfileRow {
                key: item.key.clone(),
                name: item.name.clone(),
                options: list.iter().map(|p| (p.name.clone(), p.label())).collect(),
                selected,
            });
        }
        if profile_rows.is_empty() {
            body = body.child(Note::decorative(palette, t("У предметов только обычный профиль.")));
        }
        for row in &profile_rows {
            // Выбор профиля — ряд кнопок: `Segmented` набора принимает только
            // `Copy`-значения и статичный id, а здесь значение — имя профиля
            // строкой и ряд у каждого предмета свой. Выбранный профиль —
            // кнопка `Secondary` с пометкой «выбран» в имени для диктора:
            // цвет не единственный носитель состояния.
            let item_key = row.key.clone();
            let mut choices = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
            for (i, (name, label)) in row.options.iter().enumerate() {
                let selected = *name == row.selected;
                let spoken = if selected {
                    format!("{}: {} ({})", row.name, label, t("выбран"))
                } else {
                    format!("{}: {}", row.name, label)
                };
                let choice_key = item_key.clone();
                let choice_name = name.clone();
                let id = ElementId::from(format!("shell-settings-profile-{}-{i}", row.key));
                let button = if selected {
                    Button::secondary_at(palette, id, spoken)
                } else {
                    Button::ghost_at(palette, id, spoken)
                };
                choices = choices.child(
                    button
                        .label(label.clone())
                        .disabled(!editable)
                        .focus(self.settings_focus(cx, &format!("profile:{}:{i}", row.key)))
                        .on_click(cx, move |this, _window, cx| {
                            let old = this.config.deck.profile.get(&choice_key).cloned();
                            if choice_name.is_empty() {
                                this.config.deck.profile.remove(&choice_key);
                            } else {
                                this.config.deck.profile.insert(choice_key.clone(), choice_name.clone());
                            }
                            if this.save_settings(cx) {
                                this.refresh_deck(cx);
                            } else {
                                match old {
                                    Some(old) => {
                                        this.config.deck.profile.insert(choice_key.clone(), old);
                                    }
                                    None => {
                                        this.config.deck.profile.remove(&choice_key);
                                    }
                                }
                            }
                        }),
                );
            }
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .w_full()
                    .child(div().child(row.name.clone()))
                    .child(choices),
            );
        }

        // Убранное с Пульта — вернуть.
        body = body.child(section(palette, "shell-settings-removed", "Убрано с Пульта"));
        if self.config.deck.removed.is_empty() {
            body = body.child(Note::decorative(palette, t("Ничего не убрано.")));
        }
        let removed_rows: Vec<(String, String)> = self
            .config
            .deck
            .removed
            .iter()
            .map(|key| {
                let (project, what) = key.rsplit_once('|').unwrap_or((key.as_str(), ""));
                let path = self.inputs.iter().map(|p| &p.path).find(|p| p.to_string_lossy().to_lowercase() == project);
                let name = project_label(path.map_or(Path::new(project), PathBuf::as_path));
                let label = if what == "engine" || what.is_empty() { name } else { format!("{name} · {what}") };
                (key.clone(), label)
            })
            .collect();
        for (n, (key, label)) in removed_rows.iter().enumerate() {
            let restore_key = key.clone();
            body = body.child(path_row(
                palette,
                label.clone(),
                div().child(
                    Button::ghost_at(
                        palette,
                        ElementId::named_usize("shell-settings-removed-restore", n),
                        format!("{}: {label}", t("Вернуть")),
                    )
                    .label(t("Вернуть"))
                    .disabled(!editable)
                    .focus(self.settings_focus(cx, &format!("removed:{key}")))
                    .on_click(cx, move |this, _window, cx| {
                        let Some(index) = this.config.deck.removed.iter().position(|k| *k == restore_key) else {
                            return;
                        };
                        this.config.deck.removed.remove(index);
                        if this.save_settings(cx) {
                            this.refresh_deck(cx);
                        }
                    }),
                ),
            ));
        }
        body
    }

    // ─── Запуск: быстрый запуск, окно и трей, запуски и журналы ───

    /// Переключить автозапуск (11.1): запись — только при `can_edit()` и
    /// рабочем файле, совпадающем со стандартным `config::path()`; кэш
    /// состояния обновляется лишь после успешной записи, отказ — тост.
    fn settings_set_autostart(&mut self, on: bool, cx: &mut Context<Self>) {
        let standard = autostart_standard_profile(self.working_path().as_deref(), &anvil_core::config::path());
        match autostart_set(&SystemAutostart, self.can_edit(), standard, on) {
            Ok(on) => self.settings_autostart = Some(on),
            Err(_) => self.push_toast(t("Автозапуск не изменён").to_owned(), Tone::Danger, cx),
        }
    }

    fn settings_launch(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));

        body = body.child(section(palette, "shell-settings-quick", "Быстрый запуск"));
        // Глобальное сочетание с записью следующего нажатия и состоянием
        // регистрации — `desktop_settings.rs` (состояние — `desktop_hotkey_state()`).
        body = body.child(self.desktop_settings_hotkey_block(palette, cx));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-close-after",
            "Закрывать быстрый запуск после запуска",
            self.config.quick.close_after,
            self.focus_close_after.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.quick.close_after;
                this.config.quick.close_after = on;
                if !this.save_settings(cx) {
                    this.config.quick.close_after = old;
                }
            },
        ));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-layout",
            "Искать и в русской раскладке («фь еу» = «am te»)",
            self.config.quick.layout,
            self.focus_layout.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.quick.layout;
                this.config.quick.layout = on;
                if !this.save_settings(cx) {
                    this.config.quick.layout = old;
                }
            },
        ));

        body = body.child(section(palette, "shell-settings-window", "Окно и трей"));
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-open-on", t("Открывать на")).child(
                Segmented::new(
                    palette,
                    "shell-settings-open-on",
                    t("Открывать на"),
                    vec![
                        SegmentedOption::new(OpenOn::Deck, t("Пульте")).disabled(!editable),
                        SegmentedOption::new(OpenOn::Forge, t("Кузнице")).disabled(!editable),
                        SegmentedOption::new(OpenOn::Last, t("Где был")).disabled(!editable),
                    ],
                    self.config.window.open_on,
                )
                .focus_handles(self.focus_open_on.clone())
                .on_change(cx, |this, value, _window, cx| {
                    let before = this.config.window.open_on;
                    this.config.window.open_on = value;
                    this.config.window.last = if this.mode == ShellMode::Forge { OpenOn::Forge } else { OpenOn::Deck };
                    if !this.save_settings(cx) {
                        this.config.window.open_on = before;
                    }
                    cx.notify();
                }),
            ),
        );
        // Трей: переключатель работает только когда значок реально создан
        // (`desktop_tray_ready()`); без него — отключён с пояснением, как в egui
        // (`has_tray`), а не показывает ложное текущее состояние. На ОС без
        // трея пояснение — про неподдерживаемую систему.
        let tray_ready = self.desktop_tray_ready();
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-close-tray",
            "Крестик прячет Anvil в трей",
            self.config.window.close_to_tray,
            self.focus_close_tray.clone(),
            !editable || !tray_ready,
            cx,
            |this, on, cx| {
                let old = this.config.window.close_to_tray;
                this.config.window.close_to_tray = on;
                if !this.save_settings(cx) {
                    this.config.window.close_to_tray = old;
                }
            },
        ));
        if !cfg!(windows) {
            body = body.child(Note::decorative(palette, t("Трей поддерживается только в Windows")));
        } else if !tray_ready {
            body = body.child(Note::decorative(palette, t("Трея нет: значок не создался")));
        }
        // Автозапуск (11.1): состояние — из кэша вида (реестр читается один
        // раз, не каждый кадр); переключатель работает только на Windows,
        // при `can_edit()` и стандартном профиле: запись всегда
        // «текущий exe --tray», пользовательский `--working` в неё не попадает.
        let standard_profile = autostart_standard_profile(self.working_path().as_deref(), &anvil_core::config::path());
        let autostart_on = editable
            && standard_profile
            && cfg!(windows)
            && autostart_cached_state(&mut self.settings_autostart, &SystemAutostart);
        let autostart = self.settings_switch(
            palette,
            "shell-settings-autostart",
            "Запускать Anvil при входе в Windows, сразу в трей",
            autostart_on,
            self.focus_autostart.clone(),
            !editable || !standard_profile || !cfg!(windows),
            cx,
            |this, on, cx| this.settings_set_autostart(on, cx),
        );
        let help = t("Об автозапуске Anvil");
        let info = IconButton::new(palette, "shell-settings-autostart-help", Icon::Info, help)
            .tooltip(help)
            .focus(self.settings_focus(cx, "autostart:help"))
            .on_click(cx, |this, _, cx| {
                this.settings_autostart_help = !this.settings_autostart_help;
                cx.notify();
            });
        body = body.child(div().flex().items_center().gap(px(sizes::GAP_X)).child(autostart).child(info));
        if !cfg!(windows) {
            body = body.child(Note::decorative(palette, t("Автозапуск поддерживается только в Windows")));
        } else if self.working.is_some() && !standard_profile {
            body = body.child(Note::decorative(
                palette,
                t("Автозапуск включается только в стандартном профиле настроек (не с --working)."),
            ));
        }
        if self.settings_autostart_help {
            body = body.child(Note::decorative(
                palette,
                t("Запись Anvil в «Автозагрузке» Windows (реестр, раздел Run) с этим exe."),
            ));
        }
        body = body.child(Note::decorative(
            palette,
            t("Выход из Anvil ничего не останавливает: запущенное продолжит работать."),
        ));

        body = body.child(section(palette, "shell-settings-runs", "Запуски"));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-notify-crash",
            "Уведомлять, если программа упала",
            self.config.notify_crash,
            self.focus_notify_crash.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.notify_crash;
                this.config.notify_crash = on;
                if !this.save_settings(cx) {
                    this.config.notify_crash = old;
                }
            },
        ));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-notify",
            "Уведомлять о конце долгих задач",
            self.config.notify,
            self.focus_notify.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.notify;
                this.config.notify = on;
                if !this.save_settings(cx) {
                    this.config.notify = old;
                }
            },
        ));
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-output", t("Писать вывод")).child(
                Segmented::new(
                    palette,
                    "shell-settings-output",
                    t("Писать вывод"),
                    vec![
                        SegmentedOption::new(Output::Services, t("Службы и сборки")).disabled(!editable),
                        SegmentedOption::new(Output::All, t("Всё")).disabled(!editable),
                        SegmentedOption::new(Output::Nothing, t("Ничего")).disabled(!editable),
                    ],
                    self.config.runs.output,
                )
                .focus_handles(self.focus_output.clone())
                .on_change(cx, |this, value, _window, cx| {
                    let before = this.config.runs.output;
                    this.config.runs.output = value;
                    if !this.save_settings(cx) {
                        this.config.runs.output = before;
                    }
                    cx.notify();
                }),
            ),
        );
        let output_note = match self.config.runs.output {
            Output::Services => {
                t("Вывод установленных программ не пишется — бережём диск. На запуск — до двух файлов по 5 МБ.")
            }
            Output::All => {
                t("Пишется вывод всех запусков — и установленных программ, и игр. На запуск — до двух файлов по 5 МБ.")
            }
            Output::Nothing => t("Вывод запусков в файлы не пишется."),
        };
        body = body.child(Note::decorative(palette, output_note));
        let runs_dir = self.settings_runs_dir();
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-runs-dir", t("Журналы и данные")).child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        Button::secondary(palette, "shell-settings-runs-open", t("Открыть папку"))
                            .disabled(true)
                            .focus(self.focus_runs_open.clone()),
                    )
                    .child(
                        div().flex_1().min_w(px(0.0)).child(Mono::decorative(palette, runs_dir.display().to_string())),
                    ),
            ),
        );
        body = body.child(Note::decorative(palette, t("Открытие папок оболочка GPUI пока не выполняет.")));
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-force-after", t("Принудительно останавливать через")).child(
                Segmented::new(
                    palette,
                    "shell-settings-force-after",
                    t("Принудительно останавливать через"),
                    vec![
                        SegmentedOption::new(5u32, t("5 с")).disabled(!editable),
                        SegmentedOption::new(10u32, t("10 с")).disabled(!editable),
                        SegmentedOption::new(30u32, t("30 с")).disabled(!editable),
                    ],
                    self.config.runs.force_after,
                )
                .focus_handles(self.focus_force_after.clone())
                .on_change(cx, |this, value, _window, cx| {
                    let before = this.config.runs.force_after;
                    this.config.runs.force_after = value;
                    if !this.save_settings(cx) {
                        this.config.runs.force_after = before;
                    }
                    cx.notify();
                }),
            ),
        );
        body = body.child(Note::decorative(
            palette,
            t("Столько ждать, пока программа закроется сама; потом — вопрос, остановить ли принудительно."),
        ));
        body
    }

    /// Папка журналов запусков — тем же правилом, что egui
    /// (`runs::default_dir`): портативная — рядом с `anvil.toml`, иначе
    /// `%LOCALAPPDATA%\Anvil\run`. Только текст строки: открыть папку
    /// оболочка пока не умеет (см. пояснение на вкладке).
    fn settings_runs_dir(&self) -> PathBuf {
        if let Some(config_path) = &self.config_path {
            let portable = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
            if portable.as_deref().is_some_and(|dir| config_path.parent() == Some(dir)) {
                return config_path.with_file_name("run");
            }
        }
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Anvil")
            .join("run")
    }

    // ─── Движки: редактор Godot, редакторы Unity из Hub ───

    fn settings_engines(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));

        body = body.child(section(palette, "shell-settings-godot", "Godot"));
        let editor = self.config.godot.clone();
        let configured_exists = editor.as_deref().is_some_and(|p| p.is_file());
        // Найденность — как egui: заданный путь работает только существующим
        // файлом; иначе находка снимка (`godot_found`: заданный путь или PATH,
        // живой снимок считает в фоне). Вне рабочего режима кнопки отключены,
        // а сами действия ещё и гейтит `can_edit()` внутри (`engines.rs`).
        let (dot_tone, state, label) = if configured_exists {
            let version = editor.as_deref().and_then(super::engines::godot_editor_version).unwrap_or_default();
            (Tone::Success, t("найден"), format!("Godot {version}").trim().to_owned())
        } else if editor.is_none() && self.snapshot.godot_found {
            (Tone::Success, t("найден"), "Godot".to_owned())
        } else {
            (Tone::Warning, t("не найден"), "Godot".to_owned())
        };
        let mut godot_line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(div().child(label))
            .child(Dot::decorative(palette, dot_tone))
            .child(Note::decorative(palette, state));
        if editor.is_some() {
            godot_line = godot_line.child(
                Button::ghost(palette, "shell-settings-godot-path", t("Искать в PATH"))
                    .disabled(!editable)
                    .focus(self.focus_godot_path.clone())
                    .on_click(cx, |this, _window, cx| this.reset_godot_editor(cx)),
            );
        }
        godot_line = godot_line.child(
            Button::secondary(palette, "shell-settings-godot-choose", t("Выбрать…"))
                .disabled(!editable)
                .focus(self.focus_godot_choose.clone())
                .on_click(cx, |this, _window, cx| this.choose_godot_editor(cx)),
        );
        let help = t("Запуск проекта Godot");
        body = body.child(
            godot_line.child(
                IconButton::new(palette, "shell-settings-godot-help", Icon::Info, help)
                    .tooltip(help)
                    .focus(self.settings_focus(cx, "godot:help"))
                    .on_click(cx, |this, _, cx| {
                        this.settings_godot_help = !this.settings_godot_help;
                        cx.notify();
                    }),
            ),
        );
        if self.settings_godot_help {
            body = body.child(Note::decorative(
                palette,
                t("Экспортировать и играть, играть из исходников и открыть в редакторе — на странице предмета и в меню строки Пульта."),
            ));
        }
        if let Some(path) = &editor {
            body = body.child(Mono::decorative(palette, path.display().to_string()));
        }
        let need: Vec<String> = self
            .inputs
            .iter()
            .filter(|p| p.kind == Kind::Godot)
            .map(|p| match p.engine_version.as_ref().and_then(|v| v.clone()) {
                Some(v) => format!("{} ({v})", project_label(&p.path)),
                None => project_label(&p.path),
            })
            .collect();
        if !need.is_empty() {
            body = body.child(Note::decorative(palette, format!("{} {}", t("Нужен для:"), need.join(", "))));
        }

        body = body.child(section(palette, "shell-settings-unity", "Unity"));
        let installed = self.engine_unity_editors();
        let hub_text = if installed.is_empty() { t("не найдены").to_owned() } else { installed.join(" · ") };
        body = body.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(sizes::GAP_X))
                .child(div().child(t("Редакторы из Unity Hub")))
                .child(div().flex_1().min_w(px(0.0)).child(Mono::decorative(palette, hub_text))),
        );
        body = body.child(Note::decorative(palette, t("Проект открывается в версии из его ProjectVersion.txt.")));
        for project in self.inputs.iter().filter(|p| p.kind == Kind::Unity) {
            let version = self.engine_unity_version(&project.path, Some(project));
            if version.is_empty() || installed.contains(&version) {
                continue;
            }
            body = body.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(Dot::decorative(palette, Tone::Warning))
                    .child(div().child(format!(
                        "{}: {} {version} — {}",
                        project_label(&project.path),
                        t("нужен"),
                        t("не установлен")
                    ))),
            );
        }
        body
    }

    // ─── Кузница: корни, скрытые, виды, опрос, сборка, страж, GitHub, серверы ───

    fn settings_forge(&mut self, palette: Palette, cx: &mut Context<Self>) -> Div {
        let editable = self.can_edit();
        let mut body = div().flex().flex_col().gap(px(sizes::GAP_SECTIONS));

        body = body.child(section(palette, "shell-settings-roots", "Папки с проектами"));
        body = body.child(Note::decorative(
            palette,
            t("Проект — это сама папка или её подпапка, где есть Cargo.toml, project.godot или проект Unity."),
        ));
        let roots = self.config.roots.clone();
        for (n, root) in roots.iter().enumerate() {
            let remove_path = root.clone();
            body = body.child(path_row(
                palette,
                root.display().to_string(),
                div().child(
                    IconButton::at(
                        palette,
                        ElementId::named_usize("shell-settings-root-remove", n),
                        Icon::Trash,
                        format!("{}: {}", t("Убрать папку"), root.display()),
                    )
                    .disabled(!editable)
                    .focus(self.settings_focus(cx, &format!("root:{}", root.display())))
                    .on_click(cx, move |this, _window, cx| {
                        let Some(index) = this.config.roots.iter().position(|r| *r == remove_path) else {
                            return;
                        };
                        this.config.roots.remove(index);
                        if this.save_settings(cx) {
                            this.refresh_all(cx);
                        }
                    }),
                ),
            ));
        }
        body = body.child(
            Button::secondary(palette, "shell-settings-root-add", t("Добавить папку…"))
                .disabled(!editable)
                .focus(self.focus_add_root.clone())
                .on_click(cx, |this, _window, cx| this.settings_add_root(cx)),
        );

        if !self.config.hidden.is_empty() {
            body = body.child(section(palette, "shell-settings-hidden", "Скрытые проекты"));
            let hidden = self.config.hidden.clone();
            for (n, path) in hidden.iter().enumerate() {
                let restore_path = path.clone();
                body = body.child(path_row(
                    palette,
                    project_label(path),
                    div().child(
                        Button::ghost_at(
                            palette,
                            ElementId::named_usize("shell-settings-hidden-restore", n),
                            format!("{}: {}", t("Вернуть"), project_label(path)),
                        )
                        .label(t("Вернуть"))
                        .disabled(!editable)
                        .focus(self.settings_focus(cx, &format!("hidden:{}", path.display())))
                        .on_click(cx, move |this, _window, cx| {
                            let Some(index) = this.config.hidden.iter().position(|p| *p == restore_path) else {
                                return;
                            };
                            this.config.hidden.remove(index);
                            if this.save_settings(cx) {
                                this.refresh_deck(cx);
                            }
                        }),
                    ),
                ));
            }
        }

        body = body.child(section(palette, "shell-settings-kinds", "Виды проектов"));
        for (n, (kind, label)) in
            [("rust", "Rust"), ("godot", "Godot"), ("unity", "Unity"), ("git", "Git (просто репозиторий)")]
                .iter()
                .enumerate()
        {
            let on = self.config.kinds.iter().any(|k| k.eq_ignore_ascii_case(kind));
            let kind_owned = kind.to_string();
            body = body.child(self.settings_switch(
                palette,
                match n {
                    0 => "shell-settings-kind-rust",
                    1 => "shell-settings-kind-godot",
                    2 => "shell-settings-kind-unity",
                    _ => "shell-settings-kind-git",
                },
                label,
                on,
                self.focus_kinds[n].clone(),
                !editable,
                cx,
                move |this, on, cx| {
                    let backup = this.config.kinds.clone();
                    if on {
                        if !this.config.kinds.iter().any(|k| k.eq_ignore_ascii_case(&kind_owned)) {
                            this.config.kinds.push(kind_owned.clone());
                        }
                    } else {
                        this.config.kinds.retain(|k| !k.eq_ignore_ascii_case(&kind_owned));
                    }
                    if this.save_settings(cx) {
                        this.refresh_all(cx);
                    } else {
                        this.config.kinds = backup;
                    }
                },
            ));
        }

        body = body.child(section(palette, "shell-settings-fetch", "Опрос origin"));
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-fetch", t("Проверять новые коммиты")).child(
                Segmented::new(
                    palette,
                    "shell-settings-fetch",
                    t("Проверять новые коммиты"),
                    vec![
                        SegmentedOption::new(0u32, t("вручную")).disabled(!editable),
                        SegmentedOption::new(5u32, t("5 мин")).disabled(!editable),
                        SegmentedOption::new(15u32, t("15 мин")).disabled(!editable),
                        SegmentedOption::new(60u32, t("час")).disabled(!editable),
                    ],
                    self.config.fetch_minutes,
                )
                .focus_handles(self.focus_fetch.clone())
                .on_change(cx, |this, value, _window, cx| {
                    let before = this.config.fetch_minutes;
                    this.config.fetch_minutes = value;
                    if !this.save_settings(cx) {
                        this.config.fetch_minutes = before;
                    }
                    cx.notify();
                }),
            ),
        );
        body = body.child(Note::decorative(
            palette,
            t("git fetch только узнаёт о новом на origin и ничего не меняет в рабочей копии."),
        ));

        body = body.child(section(palette, "shell-settings-build", "Сборка"));
        body = body.child(
            FieldRow::new(palette, "shell-settings-row-build-jobs", t("Сборок разом (cargo -j)")).child(
                Segmented::new(
                    palette,
                    "shell-settings-build-jobs",
                    t("Сборок разом (cargo -j)"),
                    vec![
                        SegmentedOption::new(0u32, t("авто")).disabled(!editable),
                        SegmentedOption::new(8u32, "8").disabled(!editable),
                        SegmentedOption::new(4u32, "4").disabled(!editable),
                        SegmentedOption::new(2u32, "2").disabled(!editable),
                    ],
                    self.config.build_jobs,
                )
                .focus_handles(self.focus_build_jobs.clone())
                .on_change(cx, |this, value, _window, cx| {
                    let before = this.config.build_jobs;
                    this.config.build_jobs = value;
                    if !this.save_settings(cx) {
                        this.config.build_jobs = before;
                    }
                    cx.notify();
                }),
            ),
        );
        body = body.child(Note::decorative(
            palette,
            t("Меньше — медленнее, но надёжнее: большим workspace может не хватить памяти на компоновку."),
        ));

        // Страж правил: переключатели — конфиг; повторная проверка проектов
        // и файл слов оболочка не подключают (задачи 7.4 и системные функции).
        body = body.child(section(palette, "shell-settings-guard", "Страж правил"));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-guard-enabled",
            "Проверять правила проектов",
            self.config.guard.enabled,
            self.focus_guard_enabled.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.guard.enabled;
                this.config.guard.enabled = on;
                if !this.save_settings(cx) {
                    this.config.guard.enabled = old;
                }
            },
        ));
        body = body.child(self.settings_switch(
            palette,
            "shell-settings-guard-block",
            "Не давать выпускать при нарушениях",
            self.config.guard.block_release,
            self.focus_guard_block.clone(),
            !editable,
            cx,
            |this, on, cx| {
                let old = this.config.guard.block_release;
                this.config.guard.block_release = on;
                if !this.save_settings(cx) {
                    this.config.guard.block_release = old;
                }
            },
        ));
        body = body.child(Note::decorative(
            palette,
            t("Слова, которых не должно быть в публичных репозиториях. Файл лежит рядом с anvil.toml и в git не попадает."),
        ));
        body = body.child(Note::decorative(
            palette,
            t("Открыть файл слов и перечитать правила оболочка GPUI пока не умеет: это действие egui-версии."),
        ));

        // GitHub: свой токен — в хранилище учётных данных ОС, та же запись,
        // что у egui (`github_token.rs`): поле с маской, «Сохранить» только с
        // непустым вводом, «Забыть» — когда свой токен уже есть. Без
        // `can_edit()` поле и кнопки отключены, а обработчики дополнительно
        // отказывают сами — вводить «в никуда» экран не даёт. Значение живёт
        // только в холдере поля на время ввода; после сохранения поле
        // очищается, в конфиг и журналы секрет не попадает.
        body = body.child(section(palette, "shell-settings-github", "GitHub"));
        let editable = editable && cfg!(windows);
        let token_field = self.settings_token_input(palette, cx);
        if self.settings_token_own.is_none() {
            self.settings_token_own =
                Some(super::github_token::own_present(&super::github_token::SystemTokenStore, editable));
        }
        let has_input = !self.settings_token_text.borrow().trim().is_empty();
        let mut token_line = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(sizes::GAP_X))
            .child(div().flex_1().min_w(px(0.0)).child(token_field))
            .child(
                Button::secondary(palette, "shell-settings-token-save", t("Сохранить"))
                    .disabled(!editable || !has_input)
                    .focus(self.settings_focus(cx, "token:save"))
                    .on_click(cx, |this, _window, cx| {
                        let raw = this.settings_token_text.borrow().clone();
                        match super::github_token::save_token(
                            &super::github_token::SystemTokenStore,
                            this.can_edit(),
                            &raw,
                        ) {
                            Ok(()) => {
                                this.discard_token_input();
                                this.settings_token_own = Some(true);
                                this.push_toast(t("Токен GitHub обновлён").to_owned(), Tone::Success, cx);
                            }
                            Err(_) => this.push_toast(t("Токен не сохранён").to_owned(), Tone::Danger, cx),
                        }
                        cx.notify();
                    }),
            );
        if self.settings_token_own == Some(true) {
            token_line = token_line.child(
                Button::ghost(palette, "shell-settings-token-forget", t("Забыть"))
                    .disabled(!editable)
                    .focus(self.settings_focus(cx, "token:forget"))
                    .on_click(cx, |this, _window, cx| {
                        match super::github_token::delete_token(&super::github_token::SystemTokenStore, this.can_edit())
                        {
                            Ok(()) => {
                                this.discard_token_input();
                                this.settings_token_own = Some(false);
                                this.push_toast(t("Токен GitHub обновлён").to_owned(), Tone::Success, cx);
                            }
                            Err(_) => {
                                this.push_toast(t("Не удалось удалить токен GitHub").to_owned(), Tone::Danger, cx)
                            }
                        }
                        cx.notify();
                    }),
            );
        }
        let help = t("О токене GitHub");
        body = body.child(
            token_line.child(
                IconButton::new(palette, "shell-settings-token-help", Icon::Info, help)
                    .tooltip(help)
                    .focus(self.settings_focus(cx, "token:help"))
                    .on_click(cx, |this, _, cx| {
                        this.settings_token_help = !this.settings_token_help;
                        cx.notify();
                    }),
            ),
        );
        if !self.settings_token_help {
            return body;
        }
        body = body.child(Note::decorative(
            palette,
            t("Хватит токена только на чтение (Contents, Actions, Metadata). Он хранится в хранилище учётных данных Windows и уходит только на api.github.com."),
        ));

        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Подмена автозапуска в памяти: реестр тесты не трогают.
    struct Stub {
        stored: Option<bool>,
        reads: Cell<usize>,
        writes: RefCell<Vec<bool>>,
        fail: Cell<bool>,
    }

    impl Stub {
        fn new(stored: Option<bool>) -> Self {
            Self { stored, reads: Cell::new(0), writes: RefCell::new(Vec::new()), fail: Cell::new(false) }
        }
    }

    impl AutostartStore for Stub {
        fn enabled(&self) -> Option<bool> {
            self.reads.set(self.reads.get() + 1);
            self.stored
        }

        fn set(&self, on: bool) -> Result<(), String> {
            self.writes.borrow_mut().push(on);
            if self.fail.get() {
                return Err("registry: 5".to_owned());
            }
            Ok(())
        }
    }

    fn standard() -> PathBuf {
        PathBuf::from(r"C:\Users\me\AppData\Roaming\Anvil\anvil.toml")
    }

    #[test]
    fn system_entry_is_the_standard_tray_launch() {
        assert_eq!(AUTOSTART_NAME, "Anvil");
        assert_eq!(AUTOSTART_FLAG, "--tray");
    }

    #[test]
    fn standard_profile_matches_rewritten_spellings() {
        let std_path = standard();
        for spelling in [
            r"C:\Users\me\AppData\Roaming\Anvil\anvil.toml",
            r"c:\users\me\appdata\roaming\anvil\anvil.toml",
            r"C:/Users/me/AppData/Roaming/Anvil/anvil.toml",
            r"C:\Users\me\AppData\Roaming\Anvil\.\anvil.toml",
            r"C:\Users\me\AppData\Roaming\Other\..\Anvil\anvil.toml",
            r"\\?\C:\Users\me\AppData\Roaming\Anvil\anvil.toml",
        ] {
            assert!(autostart_standard_profile(Some(Path::new(spelling)), &std_path), "{spelling}");
        }
        // Относительный путь того же файла — от текущего каталога.
        let relative = Path::new("anvil.toml");
        let from_cwd = std::env::current_dir().unwrap().join("anvil.toml");
        assert!(autostart_standard_profile(Some(relative), &from_cwd));
    }

    #[test]
    fn custom_working_profile_is_not_the_standard_one() {
        let std_path = standard();
        assert!(!autostart_standard_profile(Some(Path::new(r"E:\demo\anvil.toml")), &std_path));
        assert!(!autostart_standard_profile(
            Some(Path::new(r"C:\Users\me\AppData\Roaming\Anvil\other.toml")),
            &std_path
        ));
        assert!(!autostart_standard_profile(None, &std_path));
    }

    #[test]
    fn toggle_writes_only_with_edit_right_and_standard_profile() {
        let store = Stub::new(Some(false));
        assert!(autostart_set(&store, true, true, true).expect("on"));
        assert!(!autostart_set(&store, true, true, false).expect("off"));
        assert_eq!(store.writes.borrow().as_slice(), [true, false]);

        let refused_edit = autostart_set(&store, false, true, true).expect_err("no can_edit");
        let refused_profile = autostart_set(&store, true, false, true).expect_err("custom --working");
        assert!(!refused_edit.contains("registry") && !refused_profile.contains("registry"));
        assert_eq!(store.writes.borrow().as_slice(), [true, false], "отказы хранилище не трогают");
    }

    #[test]
    fn a_store_failure_is_an_error_and_writes_nothing_else() {
        let store = Stub::new(None);
        store.fail.set(true);
        let err = autostart_set(&store, true, true, true).expect_err("store refuses");
        assert_eq!(err, "autostart update failed");
        assert_eq!(store.writes.borrow().as_slice(), [true], "попытка одна, состояния после неё не меняем");
    }

    #[test]
    fn cached_state_reads_the_store_once_not_per_frame() {
        let store = Stub::new(Some(true));
        let mut cached = None;
        assert!(autostart_cached_state(&mut cached, &store));
        assert!(autostart_cached_state(&mut cached, &store));
        assert!(autostart_cached_state(&mut cached, &store));
        assert_eq!(store.reads.get(), 1, "реестр читается один раз, дальше — кэш");
        assert_eq!(cached, Some(true));
    }

    #[test]
    fn unsupported_platform_reads_as_off() {
        let store = Stub::new(None);
        let mut cached = None;
        assert!(!autostart_cached_state(&mut cached, &store));
        assert_eq!(cached, Some(false));
    }
}
