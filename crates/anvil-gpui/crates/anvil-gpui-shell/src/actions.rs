//! Меню строки Пульта (задача 6.2 OpenSpec `migrate-anvil-desktop`): кнопка
//! «…» виртуализированной строки ([`ShellView::row_actions`]) и её всплывающее
//! меню ([`ShellView::row_menu_overlay`]). Состав — по egui (`ui/deck.rs`,
//! `menu`): профили запуска, «Профили…», запуск из кода, страница,
//! Кузница, порядок закрепления, закрепление, убрать с Пульта. Отличия
//! этого среза, честно и без имитации:
//! - остановка — через страницу предмета (6.3): в меню строки её нет, у
//!   работающей копии есть «К окну», а страница уже доступна пунктом выше;
//! - папок в меню нет (открытия папок у оболочки пока нет); открытие Godot
//!   в редакторе, игра из исходников и выбор пути Godot — `engines.rs`
//!   (приёмка 10.9): «Открыть в Godot/Unity», «Играть из исходников» и
//!   «Путь к Godot…» в этом меню есть, экспорт из кода идёт через
//!   «Экспортировать и играть» туда же, а не в Кузницу;
//! - «Профили…» открывает вкладку «Пульт» настроек, где профили предметов
//!   выбираются сейчас; редактор пресетов (`presets.rs` egui) — отдельный
//!   диалог той же задачи 6.2 и придёт своим куском.
//!
//! Запуск и страницы дают методы соседних кусков 6.x с этими сигнатурами:
//! `open_program(index, cx)` — страница предмета, `run_item(index, from_code,
//! separate, cx)` — запуск (здесь всегда `separate = false`: обычная копия,
//! отдельную даёт страница), `switch_item(index, cx)` — переключиться на
//! работающую копию, `repeat_item(index, cx)` — повторить запуск (пока —
//! после невиданного падения, бейдж строки).
//!
//! Сохранение — только `can_edit()` плюс `save_settings(cx)`: при отказе
//! записи прежнее значение возвращается, как в `settings.rs`; порядок и
//! состав Пульта после записи пересчитываются `refresh_deck(cx)`.
//! Клавиатура меню — набор: стрелки/Home/End двигают фокус по доступным
//! пунктам, Enter/Space активируют, Escape/Tab закрывают с возвратом фокуса
//! кнопке строки; подписи сочетаний (`Ctrl+Enter`, `Alt+Enter`,
//! `Shift+Enter`, `Ctrl+P`) — те же, что в egui.

use anvil_core::config::Source;
use anvil_core::deck::{Item, Kind, chosen, numbered, profiles};
use anvil_core::deck_state as ds;
use anvil_gpui::icons::Icon;
use anvil_gpui::motion::{self, Motion};
use anvil_gpui::palette::Palette;
use anvil_gpui::{
    IconButton, Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, Tone, focus_edge_item_scrolled, menu_width,
};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, FocusHandle, Window, div};

use super::{Route, ShellView};

/// Строка словаря ядра, как принято в оболочке.
fn t(ru: &'static str) -> &'static str {
    anvil_core::i18n::t(ru)
}

/// Что делает пункт меню строки. Индекс пункта в `entries` меню набора —
/// позиция в этом же списке спецификаций (разделители считаются).
#[derive(Debug, Clone, PartialEq)]
enum RowMenuAction {
    /// Разделитель групп: видимый, но не активируется.
    Separator,
    /// Запустить с профилем: выбор запоминается, запуск — `run_item`;
    /// `from_code` — источник профиля, как в egui-`launch_profile`.
    Profile { name: String, from_code: bool },
    /// «Профили…»: вкладка «Пульт» настроек (выбор профилей предметов).
    Profiles,
    /// Запуск как в egui: из кода — свежая сборка (`Ctrl+Enter`, у Godot —
    /// экспорт и игра), иначе — установленное/экспорт/редактор движка.
    /// Исполняет `engine_run_item` (`engines.rs`), не голый `run_item`:
    /// у движков свой путь (экспорт, редактор Unity).
    Run { from_code: bool },
    /// Играть из исходников (Godot): редактор с `--path`, в обход экспорта.
    PlaySource,
    /// Открыть проект в редакторе движка (Godot `-e`, Unity `-projectPath`).
    OpenEditor,
    /// «Путь к Godot…»: выбрать exe редактора в настройках (только `can_edit()`).
    GodotPath,
    /// Страница предмета (`Alt+Enter`).
    Page,
    /// Открыть проект в Кузнице (`Shift+Enter`): предмета — выбранным.
    Forge,
    /// Поднять в порядке закрепления (сосед по той же группе).
    Up(Option<String>),
    /// Опустить в порядке закрепления (сосед по той же группе).
    Down(Option<String>),
    /// Закрепить/открепить (`Ctrl+P`); открепление уносит и псевдоним.
    Pin,
    /// Переключиться на работающую копию («К окну»).
    Switch,
    /// Повторить запуск после невиданного падения (бейдж строки).
    Repeat,
    /// Убрать с Пульта (вернуть — в настройках); опасный пункт, последний.
    Remove,
}

/// Пункт меню со стабильным ключом ручки фокуса и действием.
struct RowMenuSpec {
    id: String,
    action: RowMenuAction,
    entry: MenuEntry,
}

fn spec(id: &str, action: RowMenuAction, entry: MenuEntry) -> RowMenuSpec {
    RowMenuSpec { id: id.to_owned(), action, entry }
}

impl ShellView {
    /// Кнопка «…» строки Пульта для виртуализированного списка: одна на
    /// видимую строку, состояние меню общее на все строки (см. поля вида).
    /// Границы триггера меню захватываются только у строки-цели открытого
    /// меню: у виртуализированных соседей свои препеинты каждый кадр, и без
    /// этого условия слот якоря перезаписывал бы каждый последний кадр —
    /// не та строка, что открыта.
    pub(super) fn row_actions(&self, index: usize, palette: Palette, cx: &mut Context<Self>) -> Div {
        let Some(item) = self.items.get(index) else { return div() };
        let key = item.key.clone();
        let spoken = format!("{}: {}", t("Ещё действия"), item.name);
        let mut button =
            IconButton::at(palette, ElementId::named_usize("shell-row-actions", index), Icon::More, spoken)
                .tooltip(t("Ещё действия"));
        // Ручки по числу предметов держит `refresh_deck`; без ручки кнопка
        // была бы недозволена набором в отладке — лучше честно отключена.
        match self.focus_row_actions.get(index) {
            Some(focus) => button = button.focus(focus.clone()),
            None => button = button.disabled(true),
        }
        let click_key = key.clone();
        button = button.on_click(cx, move |this, window, cx| this.toggle_row_menu(&click_key, window, cx));
        let capture = self.row_menu.capture();
        let target = self.row_menu_for.clone();
        let cap_key = key;
        div()
            .on_children_prepainted(move |bounds, window, cx| {
                if target.borrow().as_deref() == Some(cap_key.as_str()) {
                    capture(bounds, window, cx);
                }
            })
            .child(button)
    }

    /// Щелчок/Enter по кнопке строки: открыть меню этой строки и поставить
    /// фокус на первый доступный пункт; повторно по той же строке — закрыть.
    fn toggle_row_menu(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.row_menu.is_open() && self.row_menu_for.borrow().as_deref() == Some(key) {
            self.close_row_menu(window, cx);
            return;
        }
        let Some(index) = self.items.iter().position(|item| item.key == key) else { return };
        let specs = self.row_menu_specs(index);
        let entries: Vec<MenuEntry> = specs.iter().map(|spec| spec.entry.clone()).collect();
        let handles = self.row_menu_handles(&specs, cx);
        *self.row_menu_for.borrow_mut() = Some(key.to_owned());
        self.row_menu.set_open(true);
        focus_edge_item_scrolled(&entries, &handles, Some(&self.row_menu.scroll_handle()), true, window, cx);
        cx.notify();
    }

    /// Закрыть меню строки с уходом и возвратом фокуса кнопке строки-цели.
    fn close_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.row_menu.begin_close();
        self.schedule_row_menu_finish(cx);
        self.focus_row_trigger_for_target(window, cx);
        cx.notify();
    }

    /// Закрытие Escape/Tab изнутри панели: фокус триггеру компонент уже
    /// вернул (`trigger_focus` меню), здесь только уход.
    fn close_row_menu_inside(&mut self, cx: &mut Context<Self>) {
        self.row_menu.begin_close();
        self.schedule_row_menu_finish(cx);
        cx.notify();
    }

    /// Фокус кнопке «…» строки-цели меню, если она ещё на Пульте.
    fn focus_row_trigger_for_target(&self, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.row_menu_for.borrow().clone();
        let Some(key) = key else { return };
        self.focus_row_trigger_for_key(&key, window, cx);
    }

    /// Фокус кнопке «…» предмета по ключу; предмета нет — молчим.
    fn focus_row_trigger_for_key(&self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.items.iter().position(|item| item.key == key) else { return };
        self.focus_row_trigger_at(index, window, cx);
    }

    /// Фокус кнопке «…» строки по индексу, если ручка есть.
    fn focus_row_trigger_at(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handle) = self.focus_row_actions.get(index) {
            handle.focus(window, cx);
        }
    }

    /// Завершить уход меню строки по таймеру ступени `LEAVE` (при уменьшенном
    /// движении — сразу); поколение состояния отсекает протухший таймер.
    /// Цель сбрасывается только при завершении своего ухода: переоткрытие
    /// другой строки своим поколением цель не теряет.
    fn schedule_row_menu_finish(&mut self, cx: &mut Context<Self>) {
        if Motion::reduced(cx) {
            self.row_menu.finish_close();
            *self.row_menu_for.borrow_mut() = None;
            return;
        }
        let generation = self.row_menu.generation();
        let delay = motion::duration(motion::LEAVE);
        let view = cx.entity().downgrade();
        let app = cx.to_async();
        app.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update(cx, |this, cx| {
                if this.row_menu.generation() == generation {
                    this.row_menu.finish_close();
                    *this.row_menu_for.borrow_mut() = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Сохранить правку строки только в рабочем профиле: без `can_edit()`
    /// записи нет, и вызывающий откатывает своё значение назад.
    fn row_menu_save(&mut self, cx: &mut Context<Self>) -> bool {
        self.can_edit() && self.save_settings(cx)
    }

    /// Соседи предмета в порядке закрепления и нумерации `Alt+1…9`
    /// (как строки «Закреплённое» настроек): только та же группа.
    fn row_menu_neighbors(&self, item: &Item) -> (Option<String>, Option<String>) {
        let list = numbered(&self.items, &self.config.deck);
        let Some(position) = list.iter().position(|row| row.key == item.key) else {
            return (None, None);
        };
        let neighbor = |index: Option<usize>| {
            index.and_then(|i| list.get(i)).filter(|row| row.group == item.group).map(|row| row.key.clone())
        };
        (neighbor(position.checked_sub(1)), neighbor(Some(position + 1)))
    }

    /// Состав меню строки по egui (`ui/deck.rs::menu`) с порядком и
    /// профилями этого среза. Строится и для отрисовки, и для активации —
    /// одна правда на оба раза: меню закрывается своим щелчком раньше дела.
    fn row_menu_specs(&self, index: usize) -> Vec<RowMenuSpec> {
        let mut specs: Vec<RowMenuSpec> = Vec::new();
        let Some(item) = self.items.get(index) else { return specs };
        let editable = self.can_edit();
        let look = self.looks.get(index);
        let main = look.map_or(ds::MainAction::Nothing, |look| look.main.clone());
        let crashed = look.is_some_and(|look| look.badge.is_some());

        let separator = |specs: &mut Vec<RowMenuSpec>| {
            if specs.last().is_some_and(|last| last.action != RowMenuAction::Separator) {
                specs.push(spec("separator", RowMenuAction::Separator, MenuEntry::separator()));
            }
        };

        match item.kind {
            Kind::Rust if !item.is_self() => {
                // Профили: щелчок — запустить с этим профилем; он же станет
                // выбранным для Enter (egui-`launch_profile`).
                let installed = item.bin.as_deref().is_some_and(|bin| self.snapshot.installed.contains_key(bin));
                let presets = self.config.project(&item.project).presets;
                let list = profiles(item, &presets, installed);
                let chosen_name =
                    chosen(&list, self.config.deck.profile.get(&item.key).map(String::as_str)).name.clone();
                for profile in &list {
                    let selected = profile.name == chosen_name;
                    let label =
                        if selected { format!("{} {}", profile.label(), t("(выбран)")) } else { profile.label() };
                    let mut entry = MenuItem::check(label, selected);
                    if !selected {
                        entry = entry.icon(Icon::Play);
                    }
                    specs.push(spec(
                        &format!("profile:{}", profile.name),
                        RowMenuAction::Profile {
                            name: profile.name.clone(),
                            from_code: profile.source == Source::Code,
                        },
                        MenuEntry::item(entry),
                    ));
                }
                specs.push(spec(
                    "profiles",
                    RowMenuAction::Profiles,
                    MenuEntry::item(MenuItem::new(t("Профили…")).icon(Icon::Pencil)),
                ));
                separator(&mut specs);
                specs.push(spec(
                    "run-code",
                    RowMenuAction::Run { from_code: true },
                    MenuEntry::item(MenuItem::new(t("Запустить из кода")).icon(Icon::Hammer).shortcut("Ctrl+Enter")),
                ));
            }
            Kind::Godot => {
                specs.push(spec(
                    "run-code",
                    RowMenuAction::Run { from_code: true },
                    MenuEntry::item(
                        MenuItem::new(t("Экспортировать и играть")).icon(Icon::Refresh).shortcut("Ctrl+Enter"),
                    ),
                ));
                specs.push(spec(
                    "play-source",
                    RowMenuAction::PlaySource,
                    MenuEntry::item(MenuItem::new(t("Играть из исходников")).icon(Icon::Play)),
                ));
                specs.push(spec(
                    "open-editor",
                    RowMenuAction::OpenEditor,
                    MenuEntry::item(MenuItem::new(t("Открыть в Godot")).icon(Icon::Pencil)),
                ));
                specs.push(spec(
                    "godot-path",
                    RowMenuAction::GodotPath,
                    MenuEntry::item(MenuItem::new(t("Путь к Godot…")).icon(Icon::Folder).disabled(!editable)),
                ));
            }
            Kind::Unity => {
                // Запуск Unity-предмета и есть открытие редактора (как
                // `launch_item` в egui: проект — в своей версии движка).
                specs.push(spec(
                    "editor",
                    RowMenuAction::OpenEditor,
                    MenuEntry::item(MenuItem::new(t("Открыть в Unity")).icon(Icon::Pencil)),
                ));
            }
            _ => {}
        }

        specs.push(spec(
            "page",
            RowMenuAction::Page,
            MenuEntry::item(MenuItem::new(t("Страница")).icon(Icon::ArrowRight).shortcut("Alt+Enter")),
        ));
        specs.push(spec(
            "forge",
            RowMenuAction::Forge,
            MenuEntry::item(MenuItem::new(t("Открыть в Кузнице")).icon(Icon::Hammer).shortcut("Shift+Enter")),
        ));
        separator(&mut specs);

        // Порядок: соседи в закреплении той же группы, как кнопки настроек.
        let (up_key, down_key) = self.row_menu_neighbors(item);
        specs.push(spec(
            "up",
            RowMenuAction::Up(up_key.clone()),
            MenuEntry::item(MenuItem::new(t("Выше")).icon(Icon::ChevronUp).disabled(!editable || up_key.is_none())),
        ));
        specs.push(spec(
            "down",
            RowMenuAction::Down(down_key.clone()),
            MenuEntry::item(MenuItem::new(t("Ниже")).icon(Icon::ArrowDown).disabled(!editable || down_key.is_none())),
        ));
        let pinned = self.config.deck.pinned.contains(&item.key);
        let pin = if pinned { t("Открепить") } else { t("Закрепить") };
        specs.push(spec(
            "pin",
            RowMenuAction::Pin,
            MenuEntry::item(MenuItem::new(pin).icon(Icon::Pin).shortcut("Ctrl+P").disabled(!editable)),
        ));
        separator(&mut specs);

        if matches!(main, ds::MainAction::Focus(_)) {
            specs.push(spec(
                "switch",
                RowMenuAction::Switch,
                MenuEntry::item(MenuItem::new(t("К окну")).icon(Icon::Window)),
            ));
        }
        if crashed {
            specs.push(spec(
                "repeat",
                RowMenuAction::Repeat,
                MenuEntry::item(MenuItem::new(t("Повторить запуск")).icon(Icon::Redo)),
            ));
        }
        separator(&mut specs);
        specs.push(spec(
            "remove",
            RowMenuAction::Remove,
            MenuEntry::item(MenuItem::new(t("Убрать с Пульта")).icon(Icon::Close).danger(true).disabled(!editable)),
        ));
        specs
    }

    /// Ручки фокуса пунктов по порядку записей: у разделителей — заглушки,
    /// у пунктов — стабильные из карты вида (новая ручка на кадр теряла бы
    /// место фокуса открытого меню). Остановок Tab у пунктов нет — набор.
    fn row_menu_handles(&mut self, specs: &[RowMenuSpec], cx: &mut Context<Self>) -> Vec<FocusHandle> {
        specs
            .iter()
            .map(|spec| {
                if spec.action == RowMenuAction::Separator {
                    cx.focus_handle()
                } else {
                    self.row_menu_item_focus.entry(spec.id.clone()).or_insert_with(|| cx.focus_handle()).clone()
                }
            })
            .collect()
    }

    /// Слой меню строки в корне окна: подложка щелчка мимо и панель у кнопки
    /// строки-цели, как меню ⚙ каркаса. Закрыто — пустой элемент без hitbox;
    /// цель ушла с Пульта (убранная после перечитать) — меню честно гаснет.
    pub(super) fn row_menu_overlay(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.row_menu.is_visible() {
            return div();
        }
        let Some(key) = self.row_menu_for.borrow().clone() else {
            self.row_menu.close();
            return div();
        };
        let Some(index) = self.items.iter().position(|item| item.key == key) else {
            self.row_menu.close();
            *self.row_menu_for.borrow_mut() = None;
            return div();
        };
        let specs = self.row_menu_specs(index);
        if specs.is_empty() {
            return div();
        }
        let entries: Vec<MenuEntry> = specs.iter().map(|spec| spec.entry.clone()).collect();
        let width = menu_width(window, 290.0, &entries);
        let handles = self.row_menu_handles(&specs, cx);
        let trigger = self.focus_row_actions.get(index).cloned();
        let mut layer = div().absolute().inset_0();
        if self.row_menu.is_open() {
            layer = layer.child(
                MenuScrim::new("shell-row-menu-scrim")
                    .on_dismiss(cx, |this, window, cx| this.close_row_menu(window, cx)),
            );
        }
        let mut menu = Menu::new(palette, "shell-row-menu", t("Ещё действия"), entries)
            .open(self.row_menu.is_open())
            .closing(self.row_menu.is_closing())
            .generation(self.row_menu.generation())
            .anchor_bounds(self.row_menu.anchor())
            .align(MenuAlign::End)
            .width(width)
            .scroll_handle(self.row_menu.scroll_handle())
            .focus_handles(handles)
            .container_focus(self.row_menu_container.clone())
            .on_activate(cx, |this, entry_index, window, cx| this.row_menu_activate(entry_index, window, cx))
            .on_close(cx, |this, _window, cx| this.close_row_menu_inside(cx));
        if let Some(trigger) = trigger {
            menu = menu.trigger_focus(trigger);
        }
        layer.child(menu)
    }

    /// Активация пункта: меню уходит и фокус возвращается кнопке строки,
    /// затем дело; правки порядка/закрепления/скрытия после записи
    /// пересчитывают Пульт и ставят фокус уже кнопке на новом месте.
    fn row_menu_activate(&mut self, entry_index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.row_menu_for.borrow().clone() else {
            self.close_row_menu(window, cx);
            return;
        };
        let Some(index) = self.items.iter().position(|item| item.key == key) else {
            self.close_row_menu(window, cx);
            return;
        };
        let specs = self.row_menu_specs(index);
        let Some(action) = specs.get(entry_index).map(|spec| spec.action.clone()) else {
            self.close_row_menu(window, cx);
            return;
        };
        self.close_row_menu(window, cx);
        match action {
            RowMenuAction::Separator => {}
            RowMenuAction::Profile { name, from_code } => {
                if !self.can_edit() {
                    return;
                }
                let changed = anvil_core::navigation::choose_profile(&mut self.config.deck.profile, &key, &name);
                if changed {
                    if !self.save_settings(cx) {
                        return;
                    }
                    self.refresh_deck(cx);
                }
                if let Some(run) = self.runs.iter().rev().find(|r| r.key == key && r.running() && r.profile == name) {
                    if run.service {
                        self.open_program(index, cx);
                    } else {
                        self.switch_instance(index, run.pid, cx);
                    }
                    return;
                }
                self.engine_run_item(index, from_code, false, cx);
            }
            RowMenuAction::Profiles => {
                self.settings_tab = 1;
                self.goto(Route::Settings, cx);
            }
            RowMenuAction::Run { from_code } => self.engine_run_item(index, from_code, false, cx),
            RowMenuAction::PlaySource => self.engine_play_from_source(index, cx),
            RowMenuAction::OpenEditor => self.open_engine_editor(index, cx),
            RowMenuAction::GodotPath => {
                if self.can_edit() {
                    self.choose_godot_editor(cx);
                }
            }
            RowMenuAction::Page => self.open_program(index, cx),
            RowMenuAction::Forge => {
                self.selected_program = Some(index);
                self.open_forge_project(self.items[index].project.clone(), cx);
            }
            RowMenuAction::Up(neighbor) => {
                if let Some(neighbor) = neighbor {
                    self.row_menu_swap(&key, &neighbor, window, cx);
                }
            }
            RowMenuAction::Down(neighbor) => {
                if let Some(neighbor) = neighbor {
                    self.row_menu_swap(&key, &neighbor, window, cx);
                }
            }
            RowMenuAction::Pin => self.row_menu_toggle_pin(&key, window, cx),
            RowMenuAction::Switch => self.switch_item(index, cx),
            RowMenuAction::Repeat => self.repeat_item(index, cx),
            RowMenuAction::Remove => self.row_menu_remove(&key, index, window, cx),
        }
    }

    /// Обменять предмет с закреплённым соседом в порядке Пульта (как кнопки
    /// «Выше»/«Ниже» настроек): запись, при отказе — обмен назад.
    fn row_menu_swap(&mut self, key: &str, neighbor: &str, window: &mut Window, cx: &mut Context<Self>) {
        let position = |keys: &[String], wanted: &str| keys.iter().position(|row| row == wanted);
        let keys = self.config.deck.pinned.clone();
        let (Some(a), Some(b)) = (position(&keys, key), position(&keys, neighbor)) else { return };
        self.config.deck.pinned.swap(a, b);
        if self.row_menu_save(cx) {
            self.refresh_deck(cx);
            self.focus_row_trigger_for_key(key, window, cx);
        }
    }

    /// Закрепить или открепить (как egui-`toggle_pin`): открепление уносит
    /// и псевдоним; при отказе записи прежнее возвращается целиком.
    fn row_menu_toggle_pin(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let pinned_backup = self.config.deck.pinned.clone();
        let alias_backup = self.config.deck.aliases.get(key).cloned();
        let was_pinned = match self.config.deck.pinned.iter().position(|row| row == key) {
            Some(position) => {
                self.config.deck.pinned.remove(position);
                self.config.deck.aliases.remove(key);
                true
            }
            None => {
                self.config.deck.pinned.push(key.to_owned());
                false
            }
        };
        if self.row_menu_save(cx) {
            self.refresh_deck(cx);
            self.focus_row_trigger_for_key(key, window, cx);
        } else {
            self.config.deck.pinned = pinned_backup;
            if was_pinned {
                match alias_backup {
                    Some(alias) => {
                        self.config.deck.aliases.insert(key.to_owned(), alias);
                    }
                    None => {
                        self.config.deck.aliases.remove(key);
                    }
                }
            }
        }
    }

    /// Убрать с Пульта (как egui-`remove`): запись, тост, пересчёт Пульта;
    /// фокус — кнопке строки на том же месте списка (предмет ушёл).
    fn row_menu_remove(&mut self, key: &str, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let backup = self.config.deck.removed.clone();
        if !self.config.deck.removed.iter().any(|row| row == key) {
            self.config.deck.removed.push(key.to_owned());
        }
        if self.row_menu_save(cx) {
            self.push_toast(t("Убрано с Пульта — вернуть можно в настройках").to_owned(), Tone::Neutral, cx);
            self.refresh_deck(cx);
            if !self.items.is_empty() {
                let at = index.min(self.items.len() - 1);
                self.focus_row_trigger_at(at, window, cx);
            }
        } else {
            self.config.deck.removed = backup;
        }
    }
}
