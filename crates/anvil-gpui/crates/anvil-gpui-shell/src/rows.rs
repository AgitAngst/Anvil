//! Пульт GPUI (задачи 6.2/6.4 OpenSpec `migrate-anvil-desktop`): виртуализированный
//! список строк через `uniform_list`, поиск по полям предмета, выбор стрелками
//! ↑/↓ со скроллом к выбранной, Enter/Shift+Enter/Ctrl+Enter как у egui Пульта
//! (`crates/anvil/src/ui/deck.rs::keyboard`: главное действие, Кузница, из кода;
//! Alt+Enter и Space — страница предмета), клик строки — страница предмета
//! (`open_program`), рядом со строкой — меню действий (`row_actions`).
//!
//! Клавиши ловит capture-фаза контейнера Пульта: перехват до сфокусированной
//! строки нужен, чтобы plain Enter не дал второго действия синтезом клика
//! GPUI на отпускании (модифицированные Enter GPUI и так не активирует).
//! Действуют клавиши только когда фокус в поиске, на строке или в контейнере
//! списка: кнопки и поля прочих элементов экрана ведут себя как обычно.

use anvil_core::deck::{Group, Item};
use anvil_core::deck_state as ds;
use anvil_gpui::palette::Palette;
use anvil_gpui::rows::ListRow;
use anvil_gpui::{Badge, Mono, Note, SectionLabel, Title, Tone, sizes};
use gpui::prelude::*;
use gpui::{Context, Div, ElementId, KeyDownEvent, ScrollStrategy, Window, div, px, uniform_list};

use super::{Route, ShellView, accent_gpui, col, icon_gpui};

/// Высота одной позиции `uniform_list`, px: заголовок группы и строка равны,
/// иначе виртуализация по первому элементу поедет.
const DECK_ROW_H: f32 = sizes::LIST_ROW_H;

/// Запас высоты окна под шапку Пульта вокруг списка (заголовок, поиск,
/// подзаголовок, деталь и «Недавно»): список выше не бывает, дальше скролл
/// берёт сам `uniform_list`, а не вся страница.
const DECK_LIST_RESERVE: f32 = 300.0;

/// Позиция виртуального списка: заголовок группы или предмет по глобальному
/// индексу в `items` (тот же индекс, что у `selected_program` и `looks`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeckEntry {
    Header { group: Group, count: usize },
    Item(usize),
}

/// Подходит ли предмет под запрос: каждое слово запроса — подстрока
/// объединённого текста без различия регистра (имя, подпись, бинарник, путь
/// проекта, вид и группа, состояние/чип/бейдж строки).
fn item_matches(item: &Item, look: Option<&ds::Look>, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let mut haystack = format!(
        "{} {} {} {} {} {}",
        item.name,
        item.caption,
        item.bin.as_deref().unwrap_or_default(),
        item.project.to_string_lossy(),
        item.kind.label(),
        anvil_core::deck::group_label(item.group),
    );
    if let Some(look) = look {
        haystack.push(' ');
        haystack.push_str(&look.state);
        haystack.push(' ');
        haystack.push_str(&look.chip.0);
        if let Some(mono) = &look.chip.1 {
            haystack.push(' ');
            haystack.push_str(mono);
        }
        if let Some(badge) = &look.badge {
            haystack.push(' ');
            haystack.push_str(badge);
        }
    }
    let haystack = haystack.to_lowercase();
    words.iter().all(|word| haystack.contains(word.as_str()))
}

/// Глобальные индексы предметов, видимых при запросе, в порядке Пульта.
fn deck_visible(items: &[Item], looks: &[ds::Look], query: &str) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(|word| word.to_lowercase()).collect();
    items
        .iter()
        .enumerate()
        .filter(|(index, item)| item_matches(item, looks.get(*index), &words))
        .map(|(index, _)| index)
        .collect()
}

/// Плоский список для `uniform_list`: перед каждой непустой группой — её
/// заголовок с числом видимых строк. Порядок групп — как на Пульте egui.
fn deck_entries(items: &[Item], visible: &[usize]) -> Vec<DeckEntry> {
    let mut entries = Vec::with_capacity(visible.len() + Group::ALL.len());
    for group in Group::ALL {
        let rows: Vec<usize> = visible.iter().copied().filter(|&i| items[i].group == group).collect();
        if rows.is_empty() {
            continue;
        }
        entries.push(DeckEntry::Header { group, count: rows.len() });
        entries.extend(rows.into_iter().map(DeckEntry::Item));
    }
    entries
}

/// Позиция предмета в плоском списке — индекс для `scroll_to_item`.
fn entry_position(entries: &[DeckEntry], item: usize) -> Option<usize> {
    entries.iter().position(|entry| *entry == DeckEntry::Item(item))
}

/// Выбор в видимом списке: выбранный остался виден — он же, иначе первый
/// видимый (как `Frame::new` в egui: выбранной больше нет — первая).
fn clamp_visible_selection(selected: Option<usize>, visible: &[usize]) -> Option<usize> {
    match selected {
        Some(index) if visible.contains(&index) => Some(index),
        _ => visible.first().copied(),
    }
}

/// Следующий выбор стрелкой: без перехода через край (egui: `min`/`saturating_sub`).
fn move_visible_selection(selected: Option<usize>, visible: &[usize], down: bool) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    let position = selected
        .and_then(|index| visible.iter().position(|visible| *visible == index))
        .unwrap_or(0)
        .min(visible.len() - 1);
    let next = if down { (position + 1).min(visible.len() - 1) } else { position.saturating_sub(1) };
    Some(visible[next])
}

/// Что значит Enter с этим набором модификаторов (по egui `keyboard`):
/// plain — главное действие, Shift — Кузница, Ctrl — из кода, Alt — страница.
/// Прочие сочетания (Ctrl+Shift и т.п.) egui не различает — `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeckEnter {
    Primary { shift: bool, ctrl: bool },
    Open,
}

fn deck_enter_action(shift: bool, ctrl: bool, alt: bool) -> Option<DeckEnter> {
    match (shift, ctrl, alt) {
        (false, false, false) => Some(DeckEnter::Primary { shift: false, ctrl: false }),
        (true, false, false) => Some(DeckEnter::Primary { shift: true, ctrl: false }),
        (false, true, false) => Some(DeckEnter::Primary { shift: false, ctrl: true }),
        (false, false, true) => Some(DeckEnter::Open),
        _ => None,
    }
}

impl ShellView {
    /// Видимые индексы при текущем тексте поиска Пульта.
    fn deck_visible_now(&self) -> Vec<usize> {
        let query = self.deck_search_text.borrow().clone();
        deck_visible(&self.items, &self.looks, &query)
    }

    /// Проскроллить список к выбранному предмету (в центр, как `scroll_to_me`
    /// выбранной строки в egui при движении стрелками).
    fn scroll_deck_to_selection(&self, visible: &[usize]) {
        let Some(item) = clamp_visible_selection(self.selected_program, visible) else {
            return;
        };
        let entries = deck_entries(&self.items, visible);
        if let Some(position) = entry_position(&entries, item) {
            self.deck_scroll.scroll_to_item(position, ScrollStrategy::Center);
        }
    }

    /// Клавиши Пульта в capture-фазе его контейнера: стрелки двигают выбор,
    /// Enter/Shift+Enter/Ctrl+Enter/Alt+Enter — действия выбранной строки.
    /// Работают только когда фокус в поиске Пульта, на его строке или в
    /// контейнере списка, и только без открытых диалогов/меню (как `keyboard`
    /// в egui: ни палитры, ни диалога, ни попапа). Повтор зажатого Enter
    /// действие не повторяет (`is_held`, как `repeat: false` в egui);
    /// стрелки при зажатой клавиши движутся дальше.
    fn deck_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.route != Route::Deck || self.any_dialog_open() || self.gear_menu.is_visible() {
            return;
        }
        let focused = window.focused(cx);
        let in_search = focused.as_ref() == Some(&self.focus_deck_search);
        let in_container = focused.as_ref() == Some(&self.focus_deck_list);
        let on_row = focused.as_ref().is_some_and(|handle| self.focus_programs.iter().any(|f| f == handle));
        if !in_search && !in_container && !on_row {
            return;
        }
        let visible = self.deck_visible_now();
        let mods = &event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "down" | "arrowdown" | "up" | "arrowup" => {
                // egui потребляет стрелки только без модификаторов.
                if mods.modified() {
                    return;
                }
                let down = event.keystroke.key.contains("down");
                let Some(next) = move_visible_selection(self.selected_program, &visible, down) else {
                    return;
                };
                cx.stop_propagation();
                window.prevent_default();
                self.selected_program = Some(next);
                self.scroll_deck_to_selection(&visible);
                // Из поиска фокус не уводим (печать продолжается), с строки
                // и контейнера — переносим на новую выбранную.
                if !in_search && let Some(handle) = self.focus_programs.get(next) {
                    handle.focus(window, cx);
                }
                cx.notify();
            }
            "enter" => {
                if event.is_held {
                    return;
                }
                let ctrl = mods.control || mods.platform;
                let Some(action) = deck_enter_action(mods.shift, ctrl, mods.alt) else {
                    return;
                };
                let Some(index) = clamp_visible_selection(self.selected_program, &visible) else {
                    return;
                };
                cx.stop_propagation();
                window.prevent_default();
                self.selected_program = Some(index);
                match action {
                    DeckEnter::Primary { shift, ctrl } => self.item_primary(index, shift, ctrl, cx),
                    DeckEnter::Open => self.open_program(index, cx),
                }
                cx.notify();
            }
            _ => {}
        }
    }

    /// Одна позиция `uniform_list`: заголовок группы той же высоты, что строка,
    /// или строка предмета с меню действий рядом.
    fn deck_entry(&self, palette: Palette, entry: DeckEntry, cx: &mut Context<Self>) -> Div {
        match entry {
            DeckEntry::Header { group, count } => div()
                .id(ElementId::named_usize("shell-deck-group", group as usize))
                .h(px(DECK_ROW_H))
                .w_full()
                .flex()
                .items_center()
                .child(SectionLabel::at(
                    palette,
                    ElementId::named_usize("shell-group", group as usize),
                    format!("{} · {}", anvil_core::deck::group_label(group), count),
                )),
            DeckEntry::Item(index) => {
                let item = &self.items[index];
                let look = &self.looks[index];
                let mut secondary = self.secondary(item);
                if !look.state.is_empty() {
                    secondary.push_str(&format!(" · {}", look.state));
                }
                if let Some(badge) = &look.badge {
                    secondary.push_str(&format!(" · {badge}"));
                }
                // Имя для диктора включает чип (B4): иначе источник виден только цветом.
                let chip_text = match &look.chip.1 {
                    Some(mono) if !look.chip.0.is_empty() => format!("{} {mono}", look.chip.0),
                    _ => look.chip.0.clone(),
                };
                let spoken = if chip_text.is_empty() {
                    format!("{}, {}", item.name, secondary)
                } else {
                    format!("{}, {}, {}", item.name, chip_text, secondary)
                };
                div()
                    .h(px(DECK_ROW_H))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        div().flex_1().min_w(px(0.0)).child(
                            ListRow::at(palette, ElementId::named_usize("shell-program", index), spoken)
                                .label(item.name.clone())
                                .secondary(secondary)
                                .selected(self.selected_program == Some(index))
                                .focus(self.focus_programs[index].clone())
                                .height(DECK_ROW_H)
                                // Клик — страница предмета, как щелчок по строке в egui.
                                .on_click(cx, move |this, _window, cx| {
                                    this.selected_program = Some(index);
                                    this.open_program(index, cx);
                                }),
                        ),
                    )
                    .child(self.row_actions(index, palette, cx))
            }
        }
    }

    /// Экран Пульта (маршрут `Deck`): поиск, виртуализированные строки по
    /// группам, выбранный предмет, «Недавно». Подзаголовок-счётчики — из ядра
    /// только при живом снимке (без него «0 работает» было бы выдумкой).
    pub(crate) fn deck_content(&mut self, palette: Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let mut page = Self::page_base(palette).capture_key_down(cx.listener(Self::deck_key));
        page = page.child(Title::decorative(palette, anvil_core::i18n::t("Пульт")));
        if let Some(error) = &self.load_error {
            let first_line = error.lines().next().unwrap_or(error.as_str());
            page = page.child(Badge::decorative(
                palette,
                Tone::Danger,
                format!("{}: {first_line}", anvil_core::i18n::t("Не удалось прочитать настройки")),
            ));
        }
        if self.items.is_empty() {
            page.child(Note::decorative(
                palette,
                format!(
                    "{} · {}",
                    anvil_core::i18n::t("Пульт пуст"),
                    anvil_core::i18n::count(0, ["в списке", "в списке", "в списке"], ["item", "items"])
                ),
            ))
            .child(Note::decorative(
                palette,
                anvil_core::i18n::t(
                    "Добавьте папку с проектами: Anvil найдёт программы, службы и проекты Godot и Unity",
                ),
            ))
        } else {
            let query = self.deck_search_text.borrow().clone();
            let visible = deck_visible(&self.items, &self.looks, &query);
            // Сменился запрос — выбор и скролл с нуля, как запрос палитры
            // в рендере каркаса: выбранное обязано остаться видимым.
            let query_changed = query != self.deck_query_seen;
            self.deck_query_seen.clone_from(&query);
            let clamped = clamp_visible_selection(self.selected_program, &visible);
            self.selected_program = clamped;
            let entries = deck_entries(&self.items, &visible);
            if query_changed
                && let Some(selected) = clamped
                && let Some(position) = entry_position(&entries, selected)
            {
                self.deck_scroll.scroll_to_item(position, ScrollStrategy::Top);
            }

            let subtitle = if !query.trim().is_empty() {
                anvil_core::i18n::count(visible.len(), ["в списке", "в списке", "в списке"], ["item", "items"])
            } else if self.live {
                ds::header_line(&self.looks, self.items.len())
            } else {
                anvil_core::i18n::count(self.items.len(), ["в списке", "в списке", "в списке"], ["item", "items"])
            };

            page = page
                .child(div().w_full().child(self.deck_search_field.clone()))
                .child(Note::decorative(palette, subtitle));

            if visible.is_empty() {
                page = page.child(Note::decorative(palette, anvil_core::i18n::t("Ничего не нашлось.")));
            } else {
                let list_h = (entries.len() as f32 * DECK_ROW_H)
                    .min((f32::from(window.viewport_size().height) - DECK_LIST_RESERVE).max(DECK_ROW_H * 3.0));
                let list = uniform_list(
                    "shell-deck-list",
                    entries.len(),
                    cx.processor(move |this, range, _window, cx| {
                        range
                            .map(|i| match entries.get(i) {
                                Some(entry) => this.deck_entry(palette, *entry, cx),
                                None => div().h(px(DECK_ROW_H)),
                            })
                            .collect::<Vec<Div>>()
                    }),
                )
                .track_scroll(&self.deck_scroll)
                .w_full()
                .h(px(list_h));
                page = page.child(
                    div()
                        .w_full()
                        .track_focus(&self.focus_deck_list)
                        .aria_label(anvil_core::i18n::t("Пульт").to_owned())
                        .child(list),
                );
            }

            if let Some(item) = self.selected_item() {
                let look = self.selected_program.and_then(|i| self.looks.get(i));
                let chip = look.map_or_else(String::new, |l| match &l.chip.1 {
                    Some(mono) if !l.chip.0.is_empty() => format!("{} {mono}", l.chip.0),
                    _ => l.chip.0.clone(),
                });
                let detail = format!(
                    "{} · {} · {} · {}",
                    anvil_core::deck::group_label(item.group),
                    item.bin.as_deref().unwrap_or(item.kind.label()),
                    self.chosen_profile_label(item),
                    chip
                );
                page = page
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .child(Title::at(palette, ElementId::from("shell-selected-title"), item.name.clone()))
                            .child(Badge::at(
                                palette,
                                ElementId::from("shell-selected-detail"),
                                detail.clone(),
                                Tone::Neutral,
                            ))
                            .child(Mono::decorative(palette, self.secondary(item))),
                    )
                    .child(Note::at(
                        palette,
                        ElementId::from("shell-selected-note"),
                        format!(
                            "{}: {}. {} {}",
                            anvil_core::i18n::t("Профиль"),
                            self.chosen_profile_label(item),
                            look.map_or_else(String::new, |l| format!("{}: {}.", l.state, l.hint)),
                            if self.can_edit() {
                                anvil_core::i18n::t(
                                    "Enter — главное действие · Shift+Enter — Кузница · Ctrl+Enter — из кода · клик — страница предмета."
                                )
                            } else {
                                anvil_core::i18n::t("данные только для чтения: запуск и сохранение отключены")
                            }
                        ),
                    ));
            }
            if !self.recent.is_empty() {
                let mut card = div().flex().flex_col().gap(px(sizes::GAP_Y)).child(SectionLabel::new(
                    palette,
                    "shell-recent-title",
                    anvil_core::i18n::t("Недавно"),
                ));
                for (n, row) in self.recent.iter().enumerate() {
                    // Строка — ListRow: GPUI AccessKit экспонирует интерактивные строки,
                    // а статичные Label-узлы (Note) в UIA-дерево не попадают (живой дамп).
                    // Полный текст (когда · кто — что) — имя для диктора (B4).
                    let spoken = format!("{} · {} — {}", row.when, row.who, row.what);
                    let mark_color = match row.mark.accent {
                        Some(accent) => accent_gpui(accent).swatch(palette.dark).text,
                        None => palette.weak,
                    };
                    let tone_word = match row.tone {
                        Some(ds::RecentTone::Success) => anvil_core::i18n::t("запущено").to_owned(),
                        Some(ds::RecentTone::Danger) => anvil_core::i18n::crashed(""),
                        None => String::new(),
                    };
                    let spoken = if tone_word.is_empty() { spoken } else { format!("{spoken} · {tone_word}") };
                    let line = div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(Mono::decorative(palette, row.when.clone()))
                        .child(icon_gpui(row.mark.icon).element(px(16.0), col(mark_color)))
                        .child(
                            div().flex_1().min_w(px(0.0)).child(
                                ListRow::at(palette, ElementId::named_usize("shell-recent", n), spoken)
                                    .label(format!("{} — {}", row.who, row.what))
                                    .selected(false)
                                    .focus(self.focus_recent[n].clone()),
                            ),
                        );
                    card = card.child(line);
                }
                page = page.child(card);
            }
            page
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_core::deck::Kind;
    use std::path::PathBuf;

    /// Тысяча вымышленных предметов: группы циклически, имя/бинарник — по индексу.
    fn fake_items(count: usize) -> Vec<Item> {
        (0..count)
            .map(|i| Item {
                key: format!("e:\\demo\\p{i}|bin{i}"),
                project: PathBuf::from(format!(r"E:\demo\p{i}")),
                kind: Kind::Rust,
                bin: Some(format!("bin{i}")),
                group: match i % 3 {
                    0 => Group::Programs,
                    1 => Group::Services,
                    _ => Group::Games,
                },
                name: format!("Prog{i}"),
                caption: format!("bin{i}"),
                mark: anvil_core::marks::family::neutral(anvil_core::marks::Icon::Window),
                no_git: i % 7 == 0,
            })
            .collect()
    }

    fn quiet_looks(count: usize) -> Vec<ds::Look> {
        (0..count).map(|_| ds::Look::quiet()).collect()
    }

    #[test]
    fn thousand_rows_flatten_with_group_headers() {
        let items = fake_items(1000);
        let looks = quiet_looks(1000);
        let visible = deck_visible(&items, &looks, "");
        assert_eq!(visible.len(), 1000, "пустой запрос — все строки");
        let entries = deck_entries(&items, &visible);
        // Группы каждые третью строку: Programs 334, Services 333, Games 333.
        let headers: Vec<(Group, usize)> = entries
            .iter()
            .filter_map(|entry| match entry {
                DeckEntry::Header { group, count } => Some((*group, *count)),
                DeckEntry::Item(_) => None,
            })
            .collect();
        assert_eq!(headers, [(Group::Programs, 334), (Group::Services, 333), (Group::Games, 333)]);
        assert_eq!(entries.len(), 1003, "1000 строк + 3 заголовка");
        // Позиции для скролла: заголовок Programs — 0, её строки — 1..=334.
        assert_eq!(entry_position(&entries, 0), Some(1));
        assert_eq!(entry_position(&entries, 999), Some(334), "последняя программа — 334-я в группе");
        assert_eq!(entry_position(&entries, 998), Some(1002), "последняя игра — последняя позиция");
        assert!(entries.iter().enumerate().filter(|(_, e)| matches!(e, DeckEntry::Item(_))).all(|(pos, _)| pos > 0));
    }

    #[test]
    fn search_matches_words_across_fields_without_case() {
        let mut items = fake_items(1000);
        items[42].name = "Лампа".into();
        let mut looks = quiet_looks(1000);
        looks[5].state = "работает".into();
        looks[7].chip = ("сборка".into(), Some("deadbeef".into()));

        let by_name = deck_visible(&items, &looks, "prog420");
        assert_eq!(by_name, [420], "подстрока имени без регистра");
        let second = deck_visible(&items, &looks, "PROG421 BIN421");
        assert_eq!(second, [421], "каждое слово запроса — в тексте предмета");
        let cross = deck_visible(&items, &looks, "prog421 bin420");
        assert!(cross.is_empty(), "слова из разных предметов не склеиваются");
        assert_eq!(deck_visible(&items, &looks, "лампа"), [42], "кириллица и регистр");
        assert_eq!(deck_visible(&items, &looks, "работает"), [5], "состояние строки из снимка");
        assert_eq!(deck_visible(&items, &looks, "deadbeef"), [7], "монохвост чипа");
        assert!(deck_visible(&items, &looks, "неттакого").is_empty());
        assert_eq!(deck_visible(&items, &looks, "   ").len(), 1000, "пробелы — пустой запрос");
    }

    #[test]
    fn filtered_entries_keep_group_order_and_counts() {
        let items = fake_items(1000);
        let looks = quiet_looks(1000);
        // Только службы (каждый второй по циклу групп) — заголовок один, первый.
        let visible: Vec<usize> = (0..1000).filter(|i| items[*i].group == Group::Services).collect();
        let entries = deck_entries(&items, &visible);
        assert_eq!(entries[0], DeckEntry::Header { group: Group::Services, count: 333 });
        assert_eq!(entries.len(), 334);
        assert_eq!(entry_position(&entries, 1), Some(1));
        assert_eq!(entry_position(&entries, 997), Some(333), "последняя служба — последней");
        assert_eq!(entry_position(&entries, 0), None, "скрытая фильтром строка позиции не имеет");
    }

    #[test]
    fn selection_clamps_to_first_visible_when_hidden() {
        assert_eq!(clamp_visible_selection(Some(999), &[10, 20]), Some(10));
        assert_eq!(clamp_visible_selection(None, &[10, 20]), Some(10));
        assert_eq!(clamp_visible_selection(Some(20), &[10, 20]), Some(20), "видимое выбранное не трогаем");
        assert_eq!(clamp_visible_selection(Some(0), &[]), None);
        let all: Vec<usize> = (0..1000).collect();
        assert_eq!(clamp_visible_selection(Some(500), &all), Some(500));
    }

    #[test]
    fn arrows_move_without_wrapping_at_edges() {
        let visible: Vec<usize> = (0..1000).collect();
        assert_eq!(move_visible_selection(Some(0), &visible, true), Some(1));
        assert_eq!(move_visible_selection(Some(999), &visible, true), Some(999), "вниз с последней — стоим");
        assert_eq!(move_visible_selection(Some(0), &visible, false), Some(0), "вверх с первой — стоим");
        assert_eq!(move_visible_selection(Some(500), &visible, false), Some(499));
        assert_eq!(move_visible_selection(None, &[10, 20, 30], true), Some(20), "нет выбора — от первой");
        assert_eq!(move_visible_selection(Some(30), &[10, 20, 30], true), Some(30));
        assert_eq!(move_visible_selection(Some(10), &[10, 20, 30], false), Some(10));
        assert_eq!(move_visible_selection(Some(1), &[], true), None);
        // Скрытое фильтром выбранное стрелкой ведёт от первого видимого (egui: индекс 0).
        assert_eq!(move_visible_selection(Some(7), &[10, 20, 30], true), Some(20));
        assert_eq!(move_visible_selection(Some(7), &[10, 20, 30], false), Some(10));
    }

    #[test]
    fn enter_actions_match_egui_keyboard() {
        assert_eq!(deck_enter_action(false, false, false), Some(DeckEnter::Primary { shift: false, ctrl: false }));
        assert_eq!(deck_enter_action(true, false, false), Some(DeckEnter::Primary { shift: true, ctrl: false }));
        assert_eq!(deck_enter_action(false, true, false), Some(DeckEnter::Primary { shift: false, ctrl: true }));
        assert_eq!(deck_enter_action(false, false, true), Some(DeckEnter::Open), "Alt+Enter — страница");
        assert_eq!(deck_enter_action(true, true, false), None, "Ctrl+Shift egui не различает");
        assert_eq!(deck_enter_action(true, false, true), None);
        assert_eq!(deck_enter_action(false, true, true), None);
        assert_eq!(deck_enter_action(true, true, true), None);
    }

    #[test]
    fn deck_search_strings_live_in_core_dictionary() {
        let tsv = include_str!("../../../../anvil-core/lang/en.tsv");
        let english: std::collections::HashSet<&str> = tsv
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split_once('\t'))
            .map(|(ru, _)| ru)
            .collect();
        for key in [
            "Поиск программ",
            "Очистить поиск",
            "Enter — главное действие · Shift+Enter — Кузница · Ctrl+Enter — из кода · клик — страница предмета.",
            "Ничего не нашлось.",
        ] {
            assert!(english.contains(key), "строка Пульта без английского в ядре: {key}");
        }
    }
}
