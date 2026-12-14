//! Пульт: всё, что я запускаю, одной таблицей. Enter — запустить, Ctrl+Enter — свежую сборку из
//! кода, Shift+Enter — этот проект в Кузнице, щелчок или Alt+Enter — страница предмета. Строки не
//! прыгают, пока Пульт на экране.

use std::path::PathBuf;

use anvil_core::marks::Mark;
use anvil_ui::widgets as w;
use anvil_ui::{Icon, Kind, Palette, Tone, semibold};
use eframe::egui::{self, Key, KeyboardShortcut, Modifiers, RichText, Ui, Vec2};

use crate::app::{App, Mode};
use crate::deck::{Group, Item};
use crate::i18n::{self, t};
use crate::installs;
use crate::registry::Kind as ProjectKind;

/// Главное действие строки: что сделает Enter и кнопка справа.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Main {
    /// Запустить то, что установлено (или собрано, если ставить нечего).
    Launch,
    /// Собрать из кода и запустить.
    FromCode,
    /// Программа работает — показать её окно.
    Focus(u32),
    /// Служба работает — её страница с журналом.
    Journal,
    /// Не установлена, на GitHub есть выпуск — поставить и запустить.
    Install,
    /// Открыть проект в редакторе движка.
    Editor,
    /// Нечего делать: это окно, движка нет, проект уже открыт. Почему — в подсказке.
    Nothing,
}

/// Как строка выглядит сейчас.
pub struct Look {
    /// Чип источника: слово и моно-часть.
    pub(super) chip: (String, Option<String>),
    /// Работает: PID и когда запущен.
    pub(super) running: Option<(u32, Option<i64>)>,
    /// Это само окно Anvil.
    pub(super) this: bool,
    pub(super) state: String,
    pub(super) main: Main,
    pub(super) icon: Icon,
    pub(super) hint: String,
    /// Где стоит установленная копия — для «Папка установки».
    pub(super) install_dir: Option<PathBuf>,
    /// Порт службы из профиля — хвост чипа «lantern-server :18731».
    pub(super) port: Option<u16>,
    /// Бейдж падения: «test упал», пока страницу не открыли.
    pub(super) badge: Option<String>,
    /// Работает своя сборка из кода: «Остановить» без вопроса.
    pub(super) own: bool,
    /// Выбран не «обычный» профиль — его имя.
    pub(super) profile: Option<String>,
}

/// Egui-вид строки → вид ядра (нужны только поля чипов/шапки; полный вид строит ядро в `look`).
fn core_looks(looks: &[Look]) -> Vec<anvil_core::deck_state::Look> {
    looks
        .iter()
        .map(|l| anvil_core::deck_state::Look {
            running: l.running,
            this: l.this,
            port: l.port,
            badge: l.badge.clone(),
            ..anvil_core::deck_state::Look::quiet()
        })
        .collect()
}

/// Пульт на этот кадр: предметы в порядке строк и как они выглядят. Считается один раз и нужен
/// и строкам, и чипам «Запущено» в строке состояния.
pub struct Frame {
    pub(super) items: Vec<Item>,
    pub(super) looks: Vec<Look>,
    /// Выбранная строка: та, что выбрали, или первая, если не выбирали (или выбранной больше нет).
    pub(super) selected: Option<String>,
}

impl Frame {
    pub fn new(app: &mut App) -> Frame {
        let items = app.deck_items();
        // Пока строку не выбирали — выбрана первая (проекты подгружаются не сразу, и первая меняется).
        // Выбранной больше нет (убрали, скрыли) — тоже первая: Enter действует на подсвеченную.
        let chosen = app.deck_view.selected.clone().filter(|k| items.iter().any(|i| &i.key == k));
        let selected = chosen.or_else(|| items.first().map(|i| i.key.clone()));
        let godot = if items.iter().any(|i| i.kind == ProjectKind::Godot) { app.godot_editor() } else { None };
        let looks = items.iter().map(|i| look(app, i, godot.is_some())).collect();
        Frame { items, looks, selected }
    }

    /// Чипы «Запущено»: знак, имя, время работы, ключ. Порядок — как на Пульте.
    /// Строит общее ядро; здесь только вид egui-строк приводится к ядру.
    pub fn chips(&self) -> Vec<(Mark, String, String, String)> {
        anvil_core::deck_state::running_chips(&self.items, &core_looks(&self.looks), i18n::now())
    }
}

/// Что попросили на Пульте: выполняется после отрисовки.
enum Action {
    Page(String),
    Main(Box<Item>),
    FromCode(Box<Item>),
    FromSource(Box<Item>),
    Forge(Box<Item>),
    Editor(Box<Item>),
    Pin(String),
    Remove(String),
    Stop(String, u32, PathBuf),
    StopNow(String, u32),
    Profile(Box<Item>, String),
    Profiles(PathBuf),
    Folder(PathBuf),
    GodotPath,
    AmberAdmin(PathBuf),
    AddFolder,
}

pub fn show(app: &mut App, ui: &mut Ui, frame: &Frame) {
    let (items, looks) = (&frame.items, &frame.looks);
    let mut actions = keyboard(app, ui.ctx(), items, frame.selected.as_deref());
    let p = Palette::of(ui);

    ui.label(RichText::new(t("Пульт")).font(semibold(24.0)).color(p.text));
    let subtitle = anvil_core::deck_state::header_line(&core_looks(looks), items.len());
    w::note(ui, subtitle);
    ui.add_space(18.0);

    if items.is_empty() {
        empty(app, ui, &mut actions);
        apply(app, ui.ctx(), actions);
        return;
    }

    let remote = remote_card_data(app);
    let recent = recent(app, items);
    let right = remote.is_some() || !recent.is_empty();
    let wide = ui.available_width() >= 1100.0;
    let right_w = 380.0;
    if wide && right {
        ui.horizontal_top(|ui| {
            let left_w = ui.available_width() - right_w - 14.0;
            ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(left_w);
                groups(app, ui, frame, &mut actions);
            });
            ui.add_space(14.0);
            ui.allocate_ui_with_layout(Vec2::new(right_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.set_width(right_w);
                right_column(ui, remote.as_ref(), &recent, &mut actions);
            });
        });
    } else {
        groups(app, ui, frame, &mut actions);
        if right {
            ui.add_space(4.0);
            right_column(ui, remote.as_ref(), &recent, &mut actions);
        }
    }
    apply(app, ui.ctx(), actions);
}

/// Клавиши Пульта — только когда ничто другое их не ждёт: ни палитра, ни диалог, ни меню, ни
/// элемент в фокусе (у кнопки в фокусе Enter — её щелчок, у поля — ввод).
fn keyboard(app: &mut App, ctx: &egui::Context, items: &[Item], selected: Option<&str>) -> Vec<Action> {
    let mut actions = Vec::new();
    let free = app.palette.is_none()
        && ctx.memory(|m| m.focused().is_none() && m.top_modal_layer().is_none())
        && !ctx.any_popup_open();
    if !free || items.is_empty() {
        return actions;
    }
    // Повтор зажатой клавиши не запускает ещё раз: действует только само нажатие.
    let fresh_enter = ctx.input(|i| {
        i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, pressed: true, repeat: false, .. }))
    });
    let (from_code, forge, page, enter, up, down, pin) = ctx.input_mut(|i| {
        (
            i.consume_key(Modifiers::COMMAND, Key::Enter),
            i.consume_key(Modifiers::SHIFT, Key::Enter),
            i.consume_key(Modifiers::ALT, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::Enter),
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::P)),
        )
    });
    // Alt+1…9 — закреплённые по порядку (§5.11).
    const DIGITS: [Key; 9] =
        [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
    // Только само нажатие: автоповтор зажатой клавиши не запускает ещё раз.
    let pinned = ctx.input_mut(|i| {
        let fresh = i.events.iter().find_map(|e| match e {
            egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                if modifiers.alt && !modifiers.ctrl =>
            {
                DIGITS.iter().position(|d| d == key)
            }
            _ => None,
        });
        for key in DIGITS {
            while i.consume_key(Modifiers::ALT, key) {}
        }
        fresh
    });
    if let Some(n) = pinned {
        let pins = crate::deck::numbered(items, &app.config.deck);
        if let Some(item) = pins.get(n) {
            actions.push(Action::Main(Box::new((*item).clone())));
        }
    }
    // → и Пробел — тоже страница (§5.11). Пробел не открывает палитру, как другая печать.
    let (right, space) = ctx
        .input_mut(|i| (i.consume_key(Modifiers::NONE, Key::ArrowRight), i.consume_key(Modifiers::NONE, Key::Space)));
    let mut index = selected.and_then(|k| items.iter().position(|i| i.key == k)).unwrap_or(0);
    if up || down {
        index = if down { (index + 1).min(items.len() - 1) } else { index.saturating_sub(1) };
        app.deck_view.selected = Some(items[index].key.clone());
        app.deck_view.scroll = true;
    }
    let item = &items[index];
    if fresh_enter && from_code {
        actions.push(Action::FromCode(Box::new(item.clone())));
    } else if fresh_enter && forge {
        actions.push(Action::Forge(Box::new(item.clone())));
    } else if fresh_enter && page {
        actions.push(Action::Page(item.key.clone()));
    } else if fresh_enter && enter {
        actions.push(Action::Main(Box::new(item.clone())));
    }
    if right || space {
        actions.push(Action::Page(item.key.clone()));
    }
    if pin {
        actions.push(Action::Pin(item.key.clone()));
    }
    // Печать на Пульте открывает палитру с набранным.
    let typed: String = ctx.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    });
    if !typed.trim().is_empty() && !space && !ctx.input(|i| i.modifiers.command || i.modifiers.alt) {
        super::palette::open_with(app, typed.trim_start());
    }
    actions
}

fn groups(app: &App, ui: &mut Ui, frame: &Frame, actions: &mut Vec<Action>) {
    let (items, looks, selected) = (&frame.items, &frame.looks, &frame.selected);
    for group in Group::ALL {
        let rows: Vec<usize> = (0..items.len()).filter(|&i| items[i].group == group).collect();
        if rows.is_empty() {
            continue;
        }
        let label = match group {
            Group::Programs => t("Программы"),
            Group::Services => t("Серверы и боты"),
            Group::Games => t("Godot и Unity"),
        };
        w::section_label(ui, &format!("{label} · {}", rows.len()));
        ui.add_space(8.0);
        w::card_frame(ui).inner_margin(egui::Margin::same(4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, &i) in rows.iter().enumerate() {
                let is_selected = selected.as_deref() == Some(items[i].key.as_str());
                row(app, ui, &items[i], &looks[i], is_selected, actions);
                if n + 1 < rows.len() {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
                    let p = Palette::of(ui);
                    ui.painter().hline(
                        (rect.left() + 12.0)..=(rect.right() - 12.0),
                        rect.center().y,
                        egui::Stroke::new(1.0, p.border),
                    );
                }
            }
        });
        ui.add_space(18.0);
    }
}

/// Строка предмета: знак, имя и подпись, источник, состояние, главное действие и меню.
fn row(app: &App, ui: &mut Ui, item: &Item, look: &Look, selected: bool, actions: &mut Vec<Action>) {
    let p = Palette::of(ui);
    let chip = format!("{} {}", look.chip.0, look.chip.1.as_deref().unwrap_or_default());
    let label = match &look.badge {
        Some(badge) => format!("{}, {badge}, {}, {chip}", item.name, look.state),
        None => format!("{}, {}, {chip}", item.name, look.state),
    };
    let id = egui::Id::new(("deck-row", &item.key));
    let response = w::list_row(ui, id, selected, 44.0, &label);
    if selected && app.deck_view.scroll {
        response.scroll_to_me(Some(egui::Align::Center));
    }
    if response.clicked() {
        actions.push(Action::Page(item.key.clone()));
    }
    let rect = response.rect;
    let mark = egui::Rect::from_min_size(egui::pos2(rect.left() + 12.0, rect.center().y - 14.0), Vec2::splat(28.0));
    let m = crate::adapter::mark_ui(item.mark);
    w::paint_mark(ui, mark, m.accent, m.icon);

    // Справа — постоянные колонки: источник 190, состояние 230, действия 98. Имя — в том, что осталось.
    let right = 190.0 + 16.0 + 230.0 + 16.0 + 98.0;
    let name_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 52.0, rect.top()),
        egui::pos2((rect.right() - right - 8.0).max(rect.left() + 60.0), rect.bottom()),
    );
    // Надписи строки не выделяются и не ловят щелчков: щелчок по имени — щелчок по строке.
    let mut name_ui = ui.new_child(
        egui::UiBuilder::new()
            .id(id.with("name"))
            .max_rect(name_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    name_ui.style_mut().interaction.selectable_labels = false;
    name_ui.set_clip_rect(name_rect.intersect(ui.clip_rect()));
    name_ui.spacing_mut().item_spacing.x = 8.0;
    let font = if selected { semibold(14.0) } else { egui::FontId::proportional(14.0) };
    name_ui.label(RichText::new(&item.name).font(font).color(p.text));
    if !item.caption.is_empty() {
        w::mono(&mut name_ui, &item.caption, None);
    } else if let Some(profile) = &look.profile {
        w::mono(&mut name_ui, profile, None);
    }
    if let Some(badge) = &look.badge {
        w::badge(&mut name_ui, badge, Tone::Danger);
    }
    if item.no_git {
        w::badge(&mut name_ui, t("без git"), Tone::Neutral);
    }

    let cols = egui::Rect::from_min_max(egui::pos2(rect.right() - right, rect.top()), rect.max);
    let mut right_ui = ui.new_child(
        egui::UiBuilder::new()
            .id(id.with("actions"))
            .max_rect(cols.shrink2(Vec2::new(8.0, 0.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    right_ui.style_mut().interaction.selectable_labels = false;
    right_ui.spacing_mut().item_spacing.x = 4.0;
    let more = w::icon_button(&mut right_ui, Icon::More, t("Ещё действия"));
    menu(app, &more, item, look, actions);
    let enabled = look.main != Main::Nothing;
    let main = right_ui
        .add_enabled_ui(enabled, |ui| w::icon_button(ui, look.icon, &look.hint))
        .inner
        .on_disabled_hover_text(&look.hint);
    if main.clicked() {
        actions.push(Action::Main(Box::new(item.clone())));
    }
    right_ui.add_space(12.0);
    right_ui.allocate_ui_with_layout(Vec2::new(230.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let lit = look.running.is_some() || look.this;
        if lit {
            w::dot(ui, Tone::Success);
        } else {
            w::ring(ui);
        }
        let color = if lit { p.text } else { p.weak };
        ui.add(egui::Label::new(RichText::new(&look.state).size(13.0).color(color)).truncate());
    });
    right_ui.add_space(16.0);
    right_ui.allocate_ui_with_layout(Vec2::new(190.0, 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        w::source_chip(ui, &look.chip.0, look.chip.1.as_deref());
    });
}

/// Меню строки: ещё способы запустить, Кузница, закрепить, остановить, убрать.
fn menu(app: &App, more: &egui::Response, item: &Item, look: &Look, actions: &mut Vec<Action>) {
    w::menu(more, 290.0, |ui| {
        match item.kind {
            ProjectKind::Rust if !item.is_self() => {
                // Профили: щелчок — запустить с этим профилем; он же станет выбранным для Enter.
                let installed = item.bin.as_ref().is_some_and(|b| app.installs.get(b).is_some_and(Option::is_some));
                let presets = app.config.project(&item.project).presets;
                let chosen = app.config.deck.profile.get(&item.key).cloned().unwrap_or_default();
                w::section_label(ui, t("Запустить с профилем"));
                for profile in crate::deck::profiles(item, &presets, installed) {
                    let (icon, text) = if profile.name == chosen {
                        (Icon::Check, format!("{} {}", profile.label(), t("(выбран)")))
                    } else {
                        (Icon::Play, profile.label())
                    };
                    if w::menu_item(ui, Some(icon), &text, None).clicked() {
                        actions.push(Action::Profile(Box::new(item.clone()), profile.name.clone()));
                    }
                }
                if w::menu_item(ui, Some(Icon::Pencil), t("Профили…"), None).clicked() {
                    actions.push(Action::Profiles(item.project.clone()));
                }
                w::menu_separator(ui);
                if w::menu_item(ui, Some(Icon::Hammer), t("Запустить из кода"), Some("Ctrl+Enter")).clicked()
                {
                    actions.push(Action::FromCode(Box::new(item.clone())));
                }
            }
            ProjectKind::Godot => {
                if w::menu_item(ui, Some(Icon::Refresh), t("Экспортировать и играть"), Some("Ctrl+Enter")).clicked()
                {
                    actions.push(Action::FromCode(Box::new(item.clone())));
                }
                if w::menu_item(ui, Some(Icon::Play), t("Играть из исходников"), None).clicked() {
                    actions.push(Action::FromSource(Box::new(item.clone())));
                }
                if w::menu_item(ui, Some(Icon::Pencil), t("Открыть в Godot"), None).clicked() {
                    actions.push(Action::Editor(Box::new(item.clone())));
                }
                if w::menu_item(ui, Some(Icon::Folder), t("Путь к Godot…"), None).clicked() {
                    actions.push(Action::GodotPath);
                }
            }
            ProjectKind::Unity if w::menu_item(ui, Some(Icon::Pencil), t("Открыть в Unity"), None).clicked() => {
                actions.push(Action::Editor(Box::new(item.clone())));
            }
            _ => {}
        }
        if w::menu_item(ui, Some(Icon::ArrowRight), t("Страница"), Some("Alt+Enter")).clicked() {
            actions.push(Action::Page(item.key.clone()));
        }
        if w::menu_item(ui, Some(Icon::Hammer), t("Открыть в Кузнице"), Some("Shift+Enter")).clicked() {
            actions.push(Action::Forge(Box::new(item.clone())));
        }
        w::menu_separator(ui);
        let pinned = app.config.deck.pinned.contains(&item.key);
        let pin = if pinned { t("Открепить") } else { t("Закрепить") };
        if w::menu_item(ui, Some(Icon::Pin), pin, Some("Ctrl+P")).clicked() {
            actions.push(Action::Pin(item.key.clone()));
        }
        if let Some(dir) = &look.install_dir
            && w::menu_item(ui, Some(Icon::Folder), t("Папка установки"), None).clicked()
        {
            actions.push(Action::Folder(dir.clone()));
        }
        if w::menu_item(ui, Some(Icon::Folder), t("Папка проекта"), None).clicked() {
            actions.push(Action::Folder(item.project.clone()));
        }
        w::menu_separator(ui);
        match look.running.filter(|_| !look.this) {
            // Своя сборка из кода — без вопроса; установленное и чужое — с подтверждением (§5.12).
            Some((pid, _)) if look.own => {
                if w::menu_item_danger(ui, Some(Icon::Stop), t("Остановить")).clicked() {
                    actions.push(Action::StopNow(item.name.clone(), pid));
                }
            }
            Some((pid, _)) => {
                if w::menu_item_danger(ui, Some(Icon::Stop), t("Остановить…")).clicked() {
                    actions.push(Action::Stop(item.name.clone(), pid, item.project.clone()));
                }
            }
            // Недоступное не прячется — объясняется.
            None => {
                ui.add_enabled_ui(false, |ui| w::menu_item(ui, Some(Icon::Stop), t("Остановить… (не запущено)"), None));
            }
        }
        if w::menu_item_danger(ui, Some(Icon::Close), t("Убрать с Пульта")).clicked() {
            actions.push(Action::Remove(item.key.clone()));
        }
    });
}

/// Вид строки по снимку `App` — тонкий адаптер: снимок собирается здесь (процессы,
/// история, установки, сборки, релизы уже прочитаны фоном), а решает общее ядро
/// (`anvil_core::deck_state`), то же, что у GPUI-оболочки.
pub(super) fn look(app: &App, item: &Item, godot_found: bool) -> Look {
    use anvil_core::deck_state as ds;
    let bin = item.bin.as_deref().unwrap_or_default();
    let project = app.projects.iter().find(|p| p.path == item.project);
    let installed_owned = app
        .installs
        .get(bin)
        .and_then(Option::as_ref)
        .map(|i| ds::InstalledState { current: i.current.clone(), root: installs::root(bin) });
    let target_dir = project.and_then(|p| p.meta()).map(|m| m.target_dir.clone());
    // Сборка из кода: хеш коммита, если собирал Anvil, иначе дата файла.
    let release_exe = target_dir.as_deref().map(|t| crate::launch::exe_path(t, true, bin));
    let built_label = app.builds.get(bin).copied().flatten().map(|at| {
        let hash = release_exe.as_ref().and_then(|e| app.build_info.get(&crate::builds::key(e)));
        hash.filter(|b| b.at + 5 >= at).map_or_else(|| i18n::date(at), crate::builds::label)
    });
    let copies: Vec<ds::Copy> =
        app.running(bin).iter().map(|r| ds::Copy { pid: r.pid, path: r.path.clone(), started: r.started }).collect();
    let tracked: Vec<ds::Tracked> = app
        .runs
        .iter()
        .map(|r| ds::Tracked {
            pid: r.pid,
            profile: r.profile.clone(),
            source: r.source.clone(),
            from_code: r.from_code,
            running: r.running(),
        })
        .collect();
    let release_version =
        super::install::release_for(app.remotes.get(&item.project), bin, app.config.common.prerelease)
            .map(|(_, v)| v.to_string());
    let engine = project.and_then(|p| p.engine.as_ref());
    let engine_state = engine.map_or_else(ds::EngineState::default, |e| ds::EngineState {
        present: true,
        export: e.export.clone(),
        exported_at: e.exported_at,
        version: e.version.clone().unwrap_or_default(),
        open: e.open,
        editor: e.editor.is_some(),
    });
    let godot_copies: Vec<ds::Copy> = engine_state
        .export
        .as_deref()
        .and_then(|exe| exe.file_stem())
        .map(|stem| {
            let stem = stem.to_string_lossy().into_owned();
            app.running(&stem)
                .iter()
                .map(|r| ds::Copy { pid: r.pid, path: r.path.clone(), started: r.started })
                .collect()
        })
        .unwrap_or_default();
    let presets = app.config.project(&item.project).presets;
    let input = ds::LookInput {
        item,
        presets: &presets,
        chosen_name: app.config.deck.profile.get(&item.key).map(String::as_str),
        installed: installed_owned.as_ref(),
        install_root: installs::root(bin),
        target_dir: target_dir.clone(),
        built_label,
        copies: &copies,
        tracked: &tracked,
        release_version,
        godot_found,
        engine: engine_state,
        godot_copies: &godot_copies,
        crash_profile: app.unseen_crash(&item.key).map(|r| r.profile.clone()),
        self_exe: std::env::current_exe().ok(),
        self_pid: std::process::id(),
        self_version: env!("CARGO_PKG_VERSION").to_owned(),
        now: i18n::now(),
        live: true,
    };
    let core = ds::look(&input);
    Look {
        chip: core.chip,
        running: core.running,
        this: core.this,
        state: core.state,
        main: match core.main {
            ds::MainAction::Launch => Main::Launch,
            ds::MainAction::FromCode => Main::FromCode,
            ds::MainAction::Focus(pid) => Main::Focus(pid),
            ds::MainAction::Journal => Main::Journal,
            ds::MainAction::Install => Main::Install,
            ds::MainAction::Editor => Main::Editor,
            ds::MainAction::Nothing => Main::Nothing,
        },
        icon: crate::adapter::icon_ui(core.icon),
        hint: core.hint,
        install_dir: core.install_dir,
        port: core.port,
        badge: core.badge,
        own: core.own,
        profile: core.profile,
    }
}

/// Запустить предмет с этим профилем; он же станет выбранным для Enter. Эта копия уже работает —
/// её окно (у службы — страница).
pub(super) fn launch_profile(app: &mut App, item: &Item, name: &str) {
    // Выбор запоминается (запись в anvil.toml сделает сам запуск), а запускается именно этот
    // профиль — даже если работает копия с другим.
    let changed = choose_profile(app, item, name);
    app.seen(&item.key);
    let same = app.runs.iter().rev().find(|r| r.key == item.key && r.running() && r.profile == name);
    match same.map(|r| (r.pid, r.service)) {
        Some((pid, false)) => app.focus(&item.name, pid),
        Some((_, true)) => app.open_page(item.key.clone()),
        None => {
            let code = app.profile_of(item).source == crate::config::Source::Code;
            app.launch_item(item, code);
        }
    }
    if changed && !app.launching(&item.key) {
        app.save();
    }
}

/// Закрепить или открепить.
pub(super) fn toggle_pin(app: &mut App, key: String) {
    let pinned = &mut app.config.deck.pinned;
    match pinned.iter().position(|k| *k == key) {
        Some(i) => {
            pinned.remove(i);
            // Псевдоним — у закрепления: открепили — уходит и он (как в настройках).
            app.config.deck.aliases.remove(&key);
        }
        None => pinned.push(key),
    }
    app.save();
    app.deck_view.order.clear();
}

/// Убрать с Пульта (вернуть — в настройках).
pub(super) fn remove(app: &mut App, key: String) {
    app.config.deck.removed.push(key);
    app.save();
    app.toasts.push(t("Убрано с Пульта — вернуть можно в настройках"), Tone::Neutral);
}

/// Запуск откроет страницу, а не окно программы: работает служба (её журнал). `profile` — запуск
/// этим профилем, `None` — главное действие.
pub(super) fn opens_page(app: &mut App, item: &Item, profile: Option<&str>) -> bool {
    match profile {
        Some(name) => app.runs.iter().any(|r| r.key == item.key && r.running() && r.profile == name && r.service),
        None => {
            let godot = item.kind == ProjectKind::Godot && app.godot_editor().is_some();
            look(app, item, godot).main == Main::Journal
        }
    }
}

/// Сделать профиль выбранным (без записи на диск). `true` — выбор изменился.
pub(super) fn choose_profile(app: &mut App, item: &Item, name: &str) -> bool {
    let changed = app.config.deck.profile.get(&item.key).map_or("", String::as_str) != name;
    if name.is_empty() {
        app.config.deck.profile.remove(&item.key);
    } else {
        app.config.deck.profile.insert(item.key.clone(), name.to_owned());
    }
    changed
}

/// Главное действие предмета — то же, что Enter на Пульте. Нужно и палитре.
pub fn run_main(app: &mut App, item: &Item) {
    app.deck_view.selected = Some(item.key.clone());
    app.seen(&item.key);
    let godot = item.kind == ProjectKind::Godot && app.godot_editor().is_some();
    let look = look(app, item, godot);
    match look.main {
        Main::Launch => app.launch_item(item, false),
        Main::FromCode => app.launch_item(item, true),
        Main::Focus(pid) => app.focus(&item.name, pid),
        Main::Journal => {
            // Из палитры в Кузнице — сначала на Пульт: страница живёт там.
            app.set_mode(Mode::Deck);
            app.open_page(item.key.clone());
        }
        Main::Install => app.install_and_launch(item),
        Main::Editor => app.open_editor(item),
        Main::Nothing => {}
    }
}

/// Сводка amber-admin, если среди проектов есть amber-admin.
pub(super) fn remote_card_data(app: &mut App) -> Option<(Result<crate::amber::Summary, String>, PathBuf)> {
    let dir = app
        .projects
        .iter()
        .find(|p| p.meta().is_some_and(|m| m.bins.iter().any(|b| b.name == crate::amber::ADMIN)))?
        .path
        .clone();
    let summary = app.amber.get()?.clone();
    Some((summary, dir))
}

/// Строка «Недавно»: время, знак, кто, что случилось, точка.
struct Recent {
    when: String,
    mark: Mark,
    who: String,
    what: String,
    tone: Option<Tone>,
}

/// Последние четыре запуска — новые сверху. Решает общее ядро; здесь только
/// снимок runs и перевод тона в egui-`Tone` на рисовании.
fn recent(app: &App, items: &[Item]) -> Vec<Recent> {
    use anvil_core::deck_state::{RecentEnd, RecentRun, RecentTone};
    let runs: Vec<RecentRun> = app
        .runs
        .iter()
        .map(|r| RecentRun {
            key: r.key.clone(),
            name: r.name.clone(),
            profile: r.profile.clone(),
            source: r.source.clone(),
            started: r.started,
            ended: r.ended,
            code_text: r.code.map(crate::runs::code_text),
            end: match r.end {
                crate::runs::End::Running => RecentEnd::Running,
                crate::runs::End::Closed => RecentEnd::Closed,
                crate::runs::End::Crashed => RecentEnd::Crashed,
                crate::runs::End::Stopped => RecentEnd::Stopped,
                crate::runs::End::Lost => RecentEnd::Lost,
            },
        })
        .collect();
    anvil_core::deck_state::recent(&runs, items)
        .into_iter()
        .map(|r| Recent {
            when: r.when,
            mark: r.mark,
            who: r.who,
            what: r.what,
            tone: r.tone.map(|t| match t {
                RecentTone::Success => Tone::Success,
                RecentTone::Danger => Tone::Danger,
            }),
        })
        .collect()
}

fn right_column(
    ui: &mut Ui,
    remote: Option<&(Result<crate::amber::Summary, String>, PathBuf)>,
    recent: &[Recent],
    actions: &mut Vec<Action>,
) {
    if let Some((summary, dir)) = remote {
        w::section_label(ui, t("Удалённые серверы"));
        ui.add_space(8.0);
        if remote_card(ui, summary) {
            actions.push(Action::AmberAdmin(dir.clone()));
        }
        ui.add_space(18.0);
    }
    if !recent.is_empty() {
        recent_card(ui, recent);
    }
}

fn recent_card(ui: &mut Ui, recent: &[Recent]) {
    let p = Palette::of(ui);
    w::section_label(ui, t("Недавно"));
    ui.add_space(8.0);
    w::card_frame(ui).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.style_mut().interaction.selectable_labels = false;
        for (n, row) in recent.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.set_min_height(36.0);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_sized(
                    Vec2::new(40.0, 20.0),
                    egui::Label::new(RichText::new(&row.when).font(egui::FontId::monospace(12.5)).color(p.weak)),
                );
                let m = crate::adapter::mark_ui(row.mark);
                w::item_mark(ui, m.accent, m.icon, 16.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    match row.tone {
                        Some(tone) => w::dot(ui, tone),
                        None => w::ring(ui),
                    };
                    // Кто — текстом, что случилось — приглушённо; длинное обрезается многоточием.
                    let mut job = egui::text::LayoutJob::default();
                    let font = egui::FontId::proportional(13.0);
                    job.append(&row.who, 0.0, egui::TextFormat::simple(font.clone(), p.text));
                    job.append(&format!(" — {}", row.what), 0.0, egui::TextFormat::simple(font, p.weak));
                    let text = format!("{} — {}", row.who, row.what);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(job).truncate()).on_hover_text(&text);
                    });
                });
            });
            if n + 1 < recent.len() {
                w::divider(ui);
            }
        }
    });
}

/// Карточка сводки amber-admin; `true` — нажали «Открыть amber-admin».
pub(super) fn remote_card(ui: &mut Ui, summary: &Result<crate::amber::Summary, String>) -> bool {
    let p = Palette::of(ui);
    w::card(ui, |ui| {
        match summary {
            Err(e) => {
                w::note(ui, t("сводка amber-admin не читается")).on_hover_text(e);
            }
            Ok(summary) if summary.servers.is_empty() => {
                w::note(ui, t("серверов в amber-admin нет"));
            }
            Ok(summary) => {
                for server in &summary.servers {
                    let (tone, state) = super::amber::health(&server.health);
                    let name = crate::amber::label(&server.name);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        w::dot(ui, tone);
                        ui.label(RichText::new(name).size(14.0).color(p.text));
                        if let Some(version) = &server.version {
                            ui.add_space(2.0);
                            w::mono(ui, version, None);
                        }
                        // Словом, а не только цветом точки: «2 из 2 в сети» или что с сервером.
                        let text = match (server.health.as_str(), server.online, server.members) {
                            ("up", Some(online), Some(members)) => {
                                format!("{online} {} {members} {}", t("из"), t("в сети"))
                            }
                            _ => state.to_owned(),
                        };
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(text).size(13.0).color(p.text));
                        });
                    })
                    .response
                    .on_hover_text(format!("{name}: {state}"));
                }
                ui.add_space(6.0);
                let note = format!(
                    "{} {}. {}",
                    t("Сводка amber-admin, проверено в"),
                    i18n::clock(summary.checked_at),
                    t("Anvil к серверам не подключается.")
                );
                w::note(ui, note);
            }
        }
        ui.add_space(10.0);
        w::button(ui, Kind::Secondary, Some(Icon::Server), t("Открыть amber-admin")).clicked()
    })
}

fn empty(app: &App, ui: &mut Ui, actions: &mut Vec<Action>) {
    if app.scanning {
        w::empty_state(ui, Icon::Search, t("Ищу проекты…"), t("Смотрю папки из настроек."));
        return;
    }
    w::empty_state(
        ui,
        Icon::Tiles,
        t("Пульт пуст"),
        t("Добавьте папку с проектами: Anvil найдёт программы, службы и проекты Godot и Unity"),
    );
    ui.vertical_centered(|ui| {
        if w::button(ui, Kind::Secondary, Some(Icon::Plus), t("Добавить папку…")).clicked() {
            actions.push(Action::AddFolder);
        }
    });
}

fn apply(app: &mut App, ctx: &egui::Context, actions: Vec<Action>) {
    app.deck_view.scroll = false;
    for action in actions {
        match action {
            Action::Page(key) => app.open_page(key),
            Action::Main(item) => run_main(app, &item),
            Action::FromCode(item) => {
                app.deck_view.selected = Some(item.key.clone());
                app.launch_item(&item, true);
            }
            Action::FromSource(item) => {
                app.play_from_source(&item);
            }
            Action::Forge(item) => {
                app.deck_view.selected = Some(item.key.clone());
                app.set_mode(Mode::Forge);
                app.view = crate::app::View::Project;
            }
            Action::Editor(item) => app.open_editor(&item),
            Action::Pin(key) => toggle_pin(app, key),
            Action::Remove(key) => remove(app, key),
            Action::Stop(name, pid, dir) => app.stop_confirm = Some((name, pid, dir)),
            Action::StopNow(name, pid) => app.stop_run(name, pid),
            Action::Profile(item, name) => launch_profile(app, &item, &name),
            Action::Profiles(project) => app.presets_for = Some(project),
            Action::Folder(dir) => app.report(crate::open::folder(&dir)),
            Action::GodotPath => {
                if let Some(path) = rfd::FileDialog::new().add_filter("Godot", &["exe"]).pick_file() {
                    app.set_godot(path);
                }
            }
            Action::AmberAdmin(dir) => app.open_amber_admin(&dir),
            Action::AddFolder => super::settings::add_root(app),
        }
    }
    // Время работы в строках идёт раз в минуту.
    ctx.request_repaint_after(std::time::Duration::from_secs(60));
}
