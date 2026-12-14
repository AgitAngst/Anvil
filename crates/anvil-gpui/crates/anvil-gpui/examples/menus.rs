//! Пример всплывающих меню на готовой основе набора: обычное меню
//! действий у кнопки-шестерёнки в правом верхнем углу окна (значки,
//! клавиши справа, недоступный пункт с причиной, разделители, опасный
//! последним) и длинное меню выбора у кнопки в правом нижнем углу
//! (14 пунктов, видно 10, дальше прокрутка; внизу не помещается —
//! открывается вверх; текущий профиль — галочкой).
//!
//! Проверяется по этому примеру: стрелки/Home/End пропускают
//! недоступные и ведут прокрутку за сфокусированным пунктом (пункт
//! всегда виден); первый кадр открытия встаёт сразу на конечное место;
//! Escape/Tab/щелчок мимо закрывают меню и возвращают фокус триггеру,
//! активация — туда же (счётчики и последняя активация — на панели,
//! фокус после закрытия виден кольцом на триггере); закрытое меню
//! событий не захватывает (полуслой только когда видимо); уход —
//! ступень `LEAVE`, при `--reduced` закрытие мгновенно.
//!
//! Ниже — раздельная кнопка: основное действие со своим счётчиком и
//! стрелка со своим меню профилей (`MenuAlign::End`, якорь — вся пилюля,
//! две остановки Tab на пилюлю), рядом та же пилюля отключённая.
//!
//! `cargo run --example menus -- --dark --en`

use anvil_gpui::a11y::{FocusNext, FocusPrev, install_tab_cycle, tab_stop_handle};
use anvil_gpui::buttons::{Button, IconButton};
use anvil_gpui::choice::{Segmented, SegmentedOption};
use anvil_gpui::icons::Icon;
use anvil_gpui::menu::{
    Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, MenuState, focus_edge_item_scrolled, menu_width,
};
use anvil_gpui::motion::{self, Motion, apply_system_motion};
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::select::{Select, SelectOption, focus_open_item};
use anvil_gpui::split_button::{SplitActivation, SplitButton};
use anvil_gpui::{Lang, ThemeChoice, sizes, system_language, tr, typography};
use gpui::prelude::*;
use gpui::{App, Context, FocusHandle, Window, WindowBounds, WindowOptions, div, px};
use gpui_platform::application;

fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Записей в коротком меню (с двумя разделителями).
const SHORT_ENTRIES: usize = 8;
/// Пунктов в длинном меню (видно 10, остальные — прокрутка).
const LONG_ITEMS: usize = 14;
/// Видимых строк длинного меню без прокрутки (`SELECT_ROWS` в `anvil-ui`).
const LONG_VISIBLE: usize = 10;
/// Записей в меню раздельной кнопки (профили, текущий — галочкой).
const SPLIT_ENTRIES: usize = 4;
/// Вариантов выбора в поле select (видно 10, дальше прокрутка).
const SELECT_OPTIONS: usize = 14;

/// Пункты короткого меню действий на языке `lang`: значки у всех, клавиши
/// справа, недоступный — с причиной в подписи, опасный — последним,
/// после разделителя.
fn short_entries(lang: Lang) -> Vec<MenuEntry> {
    vec![
        MenuEntry::item(MenuItem::new(tr(lang, "Настройки")).icon(Icon::Gear).shortcut("Ctrl+,")),
        MenuEntry::item(MenuItem::new(tr(lang, "О программе")).icon(Icon::Info)),
        MenuEntry::item(MenuItem::new(tr(lang, "Демо оформления…")).icon(Icon::Tiles)),
        MenuEntry::separator(),
        MenuEntry::item(MenuItem::new(tr(lang, "Открыть anvil.toml")).icon(Icon::File).shortcut("F2")),
        MenuEntry::item(MenuItem::new(tr(lang, "Выпуск (нужен CI)")).icon(Icon::Rocket).disabled(true)),
        MenuEntry::separator(),
        MenuEntry::item(MenuItem::new(tr(lang, "Удалить")).icon(Icon::Trash).danger(true)),
    ]
}

/// Пункты длинного меню выбора профилей: текущий — галочкой, восьмой
/// недоступен (стрелки его пропускают). Имена — данные примера.
fn long_entries(lang: Lang, selected: usize) -> Vec<MenuEntry> {
    (0..LONG_ITEMS)
        .map(|index| {
            MenuEntry::item(
                MenuItem::check(
                    if lang == Lang::Ru {
                        format!("Профиль {}", index + 1)
                    } else {
                        format!("Profile {}", index + 1)
                    },
                    index == selected,
                )
                .disabled(index == 7),
            )
        })
        .collect()
}

/// Пункты меню раздельной кнопки: профили, текущий — галочкой.
fn split_entries(lang: Lang, selected: usize) -> Vec<MenuEntry> {
    (0..SPLIT_ENTRIES)
        .map(|index| {
            MenuEntry::item(MenuItem::check(
                if lang == Lang::Ru {
                    format!("Профиль {}", index + 1)
                } else {
                    format!("Profile {}", index + 1)
                },
                index == selected,
            ))
        })
        .collect()
}

/// Варианты поля выбора: 14 штук (видно 10), четвёртый недоступен,
/// тринадцатый — намеренно длинный (в поле обрежется многоточием,
/// целиком — в подсказке), предвыбран он же — за десятой строкой.
fn select_options(lang: Lang) -> Vec<SelectOption<usize>> {
    (0..SELECT_OPTIONS)
        .map(|index| {
            let name = if index == 12 {
                if lang == Lang::Ru {
                    "Профиль тринадцатый, с очень длинным названием, которое не помещается в поле выбора".to_owned()
                } else {
                    "Profile thirteen, with a very long name that does not fit in the field".to_owned()
                }
            } else if lang == Lang::Ru {
                format!("Профиль {}", index + 1)
            } else {
                format!("Profile {}", index + 1)
            };
            SelectOption::new(index, name).disabled(index == 3)
        })
        .collect()
}

/// Подпись пункта короткого меню для панели результата.
fn short_label(lang: Lang, index: usize) -> String {
    match short_entries(lang).get(index) {
        Some(MenuEntry::Item(item)) => item.label_text().to_string(),
        _ => "—".to_owned(),
    }
}

/// Состояние примера меню: тема, язык, два меню со своими
/// [`MenuState`], счётчики и последняя активация.
struct MenusView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    short: MenuState,
    long: MenuState,
    split_menu: MenuState,
    split_off_menu: MenuState,
    select_state: MenuState,
    empty_select_state: MenuState,
    selected_profile: usize,
    split_selected: usize,
    select_value: usize,
    split_runs: u32,
    activations: u32,
    closes: u32,
    last: String,
    focus_theme: FocusHandle,
    focus_gear: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    focus_long_trigger: FocusHandle,
    focus_split_main: FocusHandle,
    focus_split_arrow: FocusHandle,
    focus_split_off_main: FocusHandle,
    focus_split_off_arrow: FocusHandle,
    focus_select: FocusHandle,
    focus_empty_select: FocusHandle,
    focus_short_items: [FocusHandle; SHORT_ENTRIES],
    focus_long_items: [FocusHandle; LONG_ITEMS],
    focus_split_items: [FocusHandle; SPLIT_ENTRIES],
    focus_select_items: [FocusHandle; SELECT_OPTIONS],
    focus_short_container: FocusHandle,
    focus_long_container: FocusHandle,
    focus_split_container: FocusHandle,
    focus_select_container: FocusHandle,
    focus_empty_select_container: FocusHandle,
}

impl MenusView {
    fn with(cx: &mut Context<Self>, choice: ThemeChoice, lang: Lang) -> Self {
        let focus_theme = tab_stop_handle(cx);
        let focus_gear = tab_stop_handle(cx);
        let focus_long_trigger = tab_stop_handle(cx);
        let mut short = MenuState::new();
        short.bind_trigger_focus(focus_gear.clone());
        let mut long = MenuState::new();
        long.bind_trigger_focus(focus_long_trigger.clone());
        let focus_split_main = tab_stop_handle(cx);
        let focus_split_arrow = tab_stop_handle(cx);
        let mut split_menu = MenuState::new();
        split_menu.bind_trigger_focus(focus_split_arrow.clone());
        let focus_split_off_main = tab_stop_handle(cx);
        let focus_split_off_arrow = tab_stop_handle(cx);
        let mut split_off_menu = MenuState::new();
        split_off_menu.bind_trigger_focus(focus_split_off_arrow.clone());
        let focus_select = tab_stop_handle(cx);
        let mut select_state = MenuState::new();
        select_state.bind_trigger_focus(focus_select.clone());
        let focus_empty_select = tab_stop_handle(cx);
        let mut empty_select_state = MenuState::new();
        empty_select_state.bind_trigger_focus(focus_empty_select.clone());
        MenusView {
            choice,
            appearance: None,
            lang,
            short,
            long,
            split_menu,
            split_off_menu,
            select_state,
            empty_select_state,
            selected_profile: 2,
            split_selected: 1,
            select_value: 12,
            split_runs: 0,
            activations: 0,
            closes: 0,
            last: "—".to_owned(),
            focus_theme,
            focus_gear,
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            focus_long_trigger,
            focus_split_main,
            focus_split_arrow,
            focus_split_off_main,
            focus_split_off_arrow,
            focus_select,
            focus_empty_select,
            // Ручки пунктов — НЕ остановки Tab (см. `Menu::focus_handles`).
            focus_short_items: std::array::from_fn(|_| cx.focus_handle()),
            focus_long_items: std::array::from_fn(|_| cx.focus_handle()),
            focus_split_items: std::array::from_fn(|_| cx.focus_handle()),
            focus_select_items: std::array::from_fn(|_| cx.focus_handle()),
            focus_short_container: cx.focus_handle(),
            focus_long_container: cx.focus_handle(),
            focus_split_container: cx.focus_handle(),
            focus_select_container: cx.focus_handle(),
            focus_empty_select_container: cx.focus_handle(),
        }
    }

    fn set_dark(&mut self, dark: bool, cx: &mut Context<Self>) {
        self.choice = ThemeChoice::Dark.set_dark(dark);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, cx: &mut Context<Self>) {
        self.lang = lang;
        cx.notify();
    }

    /// Единый таймер конца ухода для всех меню примера (короткое,
    /// длинное, раздельной кнопки и выбора): одна копия логики вместо
    /// показанной в шапках `split_button`/`select` на каждое меню.
    /// При «меньше движения» — сразу всем; иначе один таймер `LEAVE`,
    /// а поколение каждого состояния в захвате отсекает протухший
    /// таймер прошлого закрытия при быстром переоткрытии.
    fn schedule_finish(&mut self, cx: &mut Context<Self>) {
        if Motion::reduced(cx) {
            self.short.finish_close();
            self.long.finish_close();
            self.split_menu.finish_close();
            self.select_state.finish_close();
            return;
        }
        let short_generation = self.short.generation();
        let long_generation = self.long.generation();
        let split_generation = self.split_menu.generation();
        let select_generation = self.select_state.generation();
        let delay = motion::duration(motion::LEAVE);
        let view = cx.entity().downgrade();
        let app = cx.to_async();
        app.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update(cx, |this, cx| {
                if this.short.generation() == short_generation {
                    this.short.finish_close();
                }
                if this.long.generation() == long_generation {
                    this.long.finish_close();
                }
                if this.split_menu.generation() == split_generation {
                    this.split_menu.finish_close();
                }
                if this.select_state.generation() == select_generation {
                    this.select_state.finish_close();
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Начать уход короткого меню и завершить его по таймеру.
    fn begin_close_short(&mut self, cx: &mut Context<Self>) {
        self.short.begin_close();
        self.schedule_finish(cx);
    }

    /// Начать уход длинного меню и завершить его по таймеру.
    fn begin_close_long(&mut self, cx: &mut Context<Self>) {
        self.long.begin_close();
        self.schedule_finish(cx);
    }

    /// Щелчок/Enter по шестерёнке: открыть короткое меню (длинное при
    /// этом уходит) и поставить фокус на первый пункт — прокрутка
    /// длинного здесь не нужна, но путь один.
    fn toggle_short(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.short.is_open() {
            self.begin_close_short(cx);
        } else {
            self.long.begin_close();
            self.split_menu.begin_close();
            self.select_state.begin_close();
            self.schedule_finish(cx);
            self.short.set_open(true);
            let entries = short_entries(self.lang);
            focus_edge_item_scrolled(
                &entries,
                &self.focus_short_items,
                Some(&self.short.scroll_handle()),
                true,
                window,
                cx,
            );
            self.schedule_finish(cx);
        }
        cx.notify();
    }

    /// Щелчок/Enter по кнопке длинного меню: открыть (короткое при этом
    /// уходит), фокус — первый доступный пункт, прокрутка — за ним.
    fn toggle_long(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.long.is_open() {
            self.begin_close_long(cx);
        } else {
            self.short.begin_close();
            self.split_menu.begin_close();
            self.select_state.begin_close();
            self.schedule_finish(cx);
            self.long.set_open(true);
            let entries = long_entries(self.lang, self.selected_profile);
            focus_edge_item_scrolled(
                &entries,
                &self.focus_long_items,
                Some(&self.long.scroll_handle()),
                true,
                window,
                cx,
            );
            self.schedule_finish(cx);
        }
        cx.notify();
    }

    /// Активация короткого меню: записать результат, уйти в уход,
    /// вернуть фокус шестерёнке.
    fn activate_short(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.last = short_label(self.lang, index);
        self.activations += 1;
        self.short.begin_close();
        self.short.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    /// Активация длинного меню: выбранный профиль меняется, уход,
    /// фокус — кнопке длинного меню.
    fn activate_long(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_profile = index;
        self.last = if self.lang == Lang::Ru {
            format!("Профиль {}", index + 1)
        } else {
            format!("Profile {}", index + 1)
        };
        self.activations += 1;
        self.long.begin_close();
        self.long.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    /// Закрытие короткого меню по Escape/Tab изнутри: фокус триггеру
    /// компонент уже вернул до этого вызова.
    fn close_short(&mut self, cx: &mut Context<Self>) {
        self.closes += 1;
        self.begin_close_short(cx);
        cx.notify();
    }

    /// Закрытие длинного меню по Escape/Tab изнутри.
    fn close_long(&mut self, cx: &mut Context<Self>) {
        self.closes += 1;
        self.begin_close_long(cx);
        cx.notify();
    }

    /// Щелчок мимо короткого меню: уход и фокус шестерёнке.
    fn dismiss_short(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closes += 1;
        self.short.begin_close();
        self.short.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    /// Щелчок мимо длинного меню: уход и фокус кнопке меню.
    fn dismiss_long(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closes += 1;
        self.long.begin_close();
        self.long.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    /// Таймер конца ухода меню раздельной кнопки — тот же единый
    /// [`schedule_finish`](Self::schedule_finish), без второй копии.
    fn split_schedule_finish(&mut self, cx: &mut Context<Self>) {
        self.schedule_finish(cx);
    }

    /// Начать уход меню раздельной кнопки и вернуть фокус стрелке.
    fn split_begin_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split_menu.begin_close();
        self.split_menu.return_focus(window, cx);
        self.split_schedule_finish(cx);
        cx.notify();
    }

    /// Закрытие меню раздельной кнопки по Escape/Tab изнутри: фокус
    /// стрелке уже вернул сам `Menu`.
    fn split_close_from_inside(&mut self, cx: &mut Context<Self>) {
        self.closes += 1;
        self.split_menu.begin_close();
        self.split_schedule_finish(cx);
        cx.notify();
    }

    /// Щелчок мимо меню раздельной кнопки: уход и фокус стрелке.
    fn dismiss_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.closes += 1;
        self.split_begin_close(window, cx);
    }

    /// Открыть меню раздельной кнопки и сфокусировать крайний пункт
    /// (`first` — первый, иначе последний); остальные меню при этом
    /// уходят. Уже открытое меню так же ставит фокус на край.
    fn split_open(&mut self, first: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.short.begin_close();
        self.long.begin_close();
        self.select_state.begin_close();
        self.schedule_finish(cx);
        self.split_menu.set_open(true);
        let entries = split_entries(self.lang, self.split_selected);
        focus_edge_item_scrolled(
            &entries,
            &self.focus_split_items,
            Some(&self.split_menu.scroll_handle()),
            first,
            window,
            cx,
        );
    }

    /// Стрелка раздельной кнопки по схеме из шапки `split_button.rs`:
    /// набор только зовёт, решает обработчик примера.
    fn split_toggled(&mut self, activation: SplitActivation, window: &mut Window, cx: &mut Context<Self>) {
        match activation {
            SplitActivation::Close => self.split_begin_close(window, cx),
            SplitActivation::OpenFirst => self.split_open(true, window, cx),
            SplitActivation::OpenLast => self.split_open(false, window, cx),
            SplitActivation::Mouse => {
                if self.split_menu.is_open() {
                    self.split_begin_close(window, cx);
                } else {
                    // Мышь открыла: фокус остаётся на стрелке.
                    self.short.begin_close();
                    self.long.begin_close();
                    self.select_state.begin_close();
                    self.schedule_finish(cx);
                    self.split_menu.set_open(true);
                }
            }
            SplitActivation::Keyboard => {
                if self.split_menu.is_open() {
                    self.split_begin_close(window, cx);
                } else {
                    self.split_open(true, window, cx);
                }
            }
        }
        cx.notify();
    }

    /// Основное действие раздельной кнопки: свой счётчик, меню не трогает.
    fn split_primary(&mut self, cx: &mut Context<Self>) {
        self.split_runs += 1;
        self.last = format!("{} · {}", tr(self.lang, "Запустить"), self.split_runs);
        cx.notify();
    }

    /// Выбор в меню раздельной кнопки: профиль меняется, уход, фокус стрелке.
    fn split_chosen(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.split_selected = index;
        self.last = if self.lang == Lang::Ru {
            format!("Профиль {}", index + 1)
        } else {
            format!("Profile {}", index + 1)
        };
        self.activations += 1;
        self.split_begin_close(window, cx);
        cx.notify();
    }

    /// Переключение поля выбора по схеме из шапки `select.rs`: открыть —
    /// и фокус с прокруткой на текущий вариант (`focus_open_item` с той же
    /// ручкой, что у компонента); посреди ухода — новое поколение;
    /// закрыть — уходом единого таймера, не мгновенно.
    fn toggle_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.select_state.is_open() {
            self.select_state.begin_close();
            self.schedule_finish(cx);
        } else {
            self.short.begin_close();
            self.long.begin_close();
            self.split_menu.begin_close();
            self.schedule_finish(cx);
            self.select_state.set_open(true);
            let options = select_options(self.lang);
            focus_open_item(
                &options,
                &self.select_value,
                &self.focus_select_items,
                Some(&self.select_state.scroll_handle()),
                window,
                cx,
            );
        }
        cx.notify();
    }

    /// Щелчок мимо списка выбора: уход и фокус полю.
    fn dismiss_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.select_state.begin_close();
        self.select_state.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    /// Смена значения выбора (список и закрытые ↑/↓ — одно ядро компонента):
    /// записать, уйти, вернуть фокус полю.
    fn change_select(&mut self, value: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select_value = value;
        self.activations += 1;
        let options = select_options(self.lang);
        self.last = options
            .iter()
            .find(|option| *option.value() == value)
            .map(|option| option.label_text().to_string())
            .unwrap_or_else(|| "—".to_owned());
        self.select_state.begin_close();
        self.select_state.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    /// Закрытие списка выбора по Escape/Tab изнутри: фокус полю уже вернул `Menu`.
    fn close_select(&mut self, cx: &mut Context<Self>) {
        self.closes += 1;
        self.select_state.begin_close();
        self.schedule_finish(cx);
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

/// Слово состояния меню на языке `lang`.
fn menu_word(lang: Lang, state: &MenuState) -> &'static str {
    if state.is_open() {
        tr(lang, "Открыто")
    } else if state.is_closing() {
        tr(lang, "Уход")
    } else {
        tr(lang, "Закрыто")
    }
}

impl Render for MenusView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        if let Ok(path) = std::env::var("ANVIL_GPUI_A11Y_DUMP")
            && let Some(json) = window.debug_a11y_tree_json()
        {
            let _ = std::fs::write(&path, json);
        }
        let dark = self.choice.is_dark_in_window(window);
        let palette = Palette::new(dark, Accent::default());
        let lang = self.lang;

        // Шестерёнка-триггер короткого меню в правом верхнем углу; границы
        // меряет `capture` обёртки (см. шапку модуля `menu`).
        let gear_trigger = div().on_children_prepainted(self.short.capture()).child(
            IconButton::new(palette, "gear-menu-trigger", Icon::Gear, tr(lang, "Настройки"))
                .focus(self.focus_gear.clone())
                .on_click(cx, |this, window, cx| this.toggle_short(window, cx)),
        );

        let header = div()
            .h(px(sizes::TOP_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .bg(col(palette.surface))
            .border_b_1()
            .border_color(col(palette.border))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .font(typography::SCREEN_TITLE.font())
                    .text_size(typography::SCREEN_TITLE.size_px())
                    .text_color(col(palette.text))
                    .child(tr(lang, "Меню").to_owned()),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        IconButton::new(
                            palette,
                            "toggle-theme",
                            if dark { Icon::Sun } else { Icon::Moon },
                            if dark { tr(lang, "Светлая") } else { tr(lang, "Тёмная") },
                        )
                        .focus(self.focus_theme.clone())
                        .on_click(cx, |this, window, cx| {
                            let dark = this.choice.is_dark_in_window(window);
                            this.set_dark(!dark, cx);
                        }),
                    )
                    .child(
                        Segmented::new(
                            palette,
                            "lang",
                            tr(lang, "Язык"),
                            vec![SegmentedOption::new(Lang::Ru, "RU"), SegmentedOption::new(Lang::En, "EN")],
                            self.lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, lang, _window, cx| this.set_lang(lang, cx)),
                    )
                    .child(gear_trigger),
            );

        // Кнопка длинного меню у правого нижнего края основной области:
        // под ней 14 пунктам внизу не помещается — меню открывается вверх.
        let long_trigger = div().on_children_prepainted(self.long.capture()).child(
            Button::secondary(palette, "long-menu-trigger", tr(lang, "Открыть длинное меню"))
                .focus(self.focus_long_trigger.clone())
                .on_click(cx, |this, window, cx| this.toggle_long(window, cx)),
        );

        let result_line = format!(
            "{}: {} · {}: {} · {}: {} ({}) · {} ({}) · {}: {}",
            tr(lang, "Последняя активация"),
            self.last,
            tr(lang, "Всего нажатий"),
            self.activations,
            tr(lang, "Закрыто"),
            self.closes,
            menu_word(lang, &self.short),
            tr(lang, "Длинное меню"),
            menu_word(lang, &self.long),
            tr(lang, "Раздельная кнопка"),
            self.split_runs,
        );
        let result_line = format!(
            "{result_line} · {}: {}",
            tr(lang, "Профиль"),
            select_options(lang)
                .iter()
                .find(|option| *option.value() == self.select_value)
                .map(|option| option.label_text().to_string())
                .unwrap_or_else(|| "—".to_owned()),
        );

        // Раздельная кнопка: основное действие — свой счётчик, стрелка —
        // своё меню; две остановки Tab (основная часть, затем стрелка).
        // Рядом — та же пилюля отключённая: без фокуса и обработчиков.
        let split_on = SplitButton::primary(palette, "run-split", tr(lang, "Запустить"), tr(lang, "Другие профили…"))
            .icon(Some(Icon::Play))
            .focus_main(self.focus_split_main.clone())
            .focus_arrow(self.focus_split_arrow.clone())
            .menu_state(&self.split_menu)
            .on_primary(cx, |this, _window, cx| this.split_primary(cx))
            .on_toggle_menu(cx, |this, activation, window, cx| this.split_toggled(activation, window, cx));
        let split_off = SplitButton::secondary(
            palette,
            "run-split-off",
            tr(lang, "Запустить (недоступна)"),
            tr(lang, "Другие профили (недоступно)"),
        )
        .disabled(true)
        .focus_main(self.focus_split_off_main.clone())
        .focus_arrow(self.focus_split_off_arrow.clone())
        .menu_state(&self.split_off_menu);

        let content = div()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_CARDS))
            .bg(col(palette.bg))
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(
                        lang,
                        "Обычное меню у правого верхнего угла; длинное — у правого нижнего: внизу не помещается и открывается вверх, стрелки прокручивают список к сфокусированному пункту",
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .p(px(sizes::CARD_PAD))
                    .rounded(px(sizes::RADIUS_CARD))
                    .bg(col(palette.card))
                    .border_1()
                    .border_color(col(palette.border))
                    .child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
                            .text_color(col(palette.text))
                            .child(result_line),
                    ),
            )
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Раздельная кнопка").to_owned()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(split_on)
                    .child(split_off),
            )
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(tr(lang, "Профиль").to_owned()),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        div()
                            .on_children_prepainted(self.select_state.capture())
                            .child(
                                Select::new(
                                    palette,
                                    "profile-select",
                                    "profile-select-list",
                                    tr(lang, "Профиль"),
                                    select_options(lang),
                                    self.select_value,
                                    260.0,
                                )
                                .focus(self.focus_select.clone())
                                .item_focus_handles(self.focus_select_items.to_vec())
                                .container_focus(self.focus_select_container.clone())
                                .open(self.select_state.is_open())
                                .closing(self.select_state.is_closing())
                                .generation(self.select_state.generation())
                                .scroll_handle(self.select_state.scroll_handle())
                                .anchor_bounds(self.select_state.anchor())
                                .on_toggle(cx, |this, window, cx| this.toggle_select(window, cx))
                                .on_change(cx, |this, value, window, cx| this.change_select(value, window, cx))
                                .on_close(cx, |this, _window, cx| this.close_select(cx)),
                            ),
                    )
                    .child(
                        div()
                            .on_children_prepainted(self.empty_select_state.capture())
                            .child(
                                Select::new(
                                    palette,
                                    "empty-select",
                                    "empty-select-list",
                                    tr(lang, "Пустой список"),
                                    Vec::<SelectOption<usize>>::new(),
                                    0usize,
                                    180.0,
                                )
                                .focus(self.focus_empty_select.clone())
                                .item_focus_handles(Vec::new())
                                .container_focus(self.focus_empty_select_container.clone())
                                .open(self.empty_select_state.is_open())
                                .closing(self.empty_select_state.is_closing())
                                .generation(self.empty_select_state.generation())
                                .scroll_handle(self.empty_select_state.scroll_handle())
                                .anchor_bounds(self.empty_select_state.anchor())
                                .on_toggle(cx, |_this, _window, _cx| {}),
                            ),
                    ),
            )
            .child(div().flex_1().min_h(px(0.0)))
            .child(div().w_full().flex().flex_row().justify_end().child(long_trigger));

        let status = div()
            .h(px(sizes::STATUS_BAR_H))
            .w_full()
            .px(px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .bg(col(palette.surface))
            .border_t_1()
            .border_color(col(palette.border))
            .child(
                div()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(format!("{}: {}", tr(lang, "Действия"), menu_word(lang, &self.short))),
            );

        let mut root = div()
            .flex()
            .flex_col()
            .relative()
            .size_full()
            .bg(col(palette.bg))
            .font(typography::BODY.font())
            .text_size(typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .child(header)
            .child(content)
            .child(status);

        // Подложка — только пока меню открыто (в уходе её уже нет, и
        // события не захватывает никто); панель — пока видимо.
        // Закрытое меню не рисуется и события не захватывает.
        if self.short.is_open() {
            root = root.child(
                MenuScrim::new("gear-menu-scrim").on_dismiss(cx, |this, window, cx| this.dismiss_short(window, cx)),
            );
        }
        if self.short.is_visible() {
            let entries = short_entries(lang);
            root = root.child(
                Menu::new(palette, "gear-menu", tr(lang, "Действия"), entries.clone())
                    .open(self.short.is_open())
                    .closing(self.short.is_closing())
                    .generation(self.short.generation())
                    .anchor_bounds(self.short.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .scroll_handle(self.short.scroll_handle())
                    .focus_handles(self.focus_short_items.to_vec())
                    .container_focus(self.focus_short_container.clone())
                    .trigger_focus(self.focus_gear.clone())
                    .on_activate(cx, |this, index, window, cx| this.activate_short(index, window, cx))
                    .on_close(cx, |this, _window, cx| this.close_short(cx)),
            );
        }
        if self.long.is_open() {
            root = root.child(
                MenuScrim::new("long-menu-scrim").on_dismiss(cx, |this, window, cx| this.dismiss_long(window, cx)),
            );
        }
        if self.long.is_visible() {
            let entries = long_entries(lang, self.selected_profile);
            root = root.child(
                Menu::new(palette, "long-menu", tr(lang, "Профили"), entries.clone())
                    .open(self.long.is_open())
                    .closing(self.long.is_closing())
                    .generation(self.long.generation())
                    .anchor_bounds(self.long.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .max_visible_rows(LONG_VISIBLE)
                    .scroll_handle(self.long.scroll_handle())
                    .focus_handles(self.focus_long_items.to_vec())
                    .container_focus(self.focus_long_container.clone())
                    .trigger_focus(self.focus_long_trigger.clone())
                    .on_activate(cx, |this, index, window, cx| this.activate_long(index, window, cx))
                    .on_close(cx, |this, _window, cx| this.close_long(cx)),
            );
        }
        // Меню раздельной кнопки: scrim у корня, панель правым краем по
        // всей пилюле (якорь снимает сама пилюля через `menu_state`).
        if self.split_menu.is_open() {
            root = root.child(
                MenuScrim::new("run-split-scrim").on_dismiss(cx, |this, window, cx| this.dismiss_split(window, cx)),
            );
        }
        if self.split_menu.is_visible() {
            let entries = split_entries(lang, self.split_selected);
            root = root.child(
                Menu::new(palette, "run-split-menu", tr(lang, "Другие профили…"), entries.clone())
                    .open(self.split_menu.is_open())
                    .closing(self.split_menu.is_closing())
                    .generation(self.split_menu.generation())
                    .anchor_bounds(self.split_menu.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .scroll_handle(self.split_menu.scroll_handle())
                    .focus_handles(self.focus_split_items.to_vec())
                    .container_focus(self.focus_split_container.clone())
                    .trigger_focus(self.focus_split_arrow.clone())
                    .on_activate(cx, |this, index, window, cx| this.split_chosen(index, window, cx))
                    .on_close(cx, |this, _window, cx| this.split_close_from_inside(cx)),
            );
        }
        // Список выбора рисует сам `Select`; у корня ему нужна только
        // подложка на время открытого состояния.
        if self.select_state.is_open() {
            root = root.child(
                MenuScrim::new("profile-select-scrim")
                    .on_dismiss(cx, |this, window, cx| this.dismiss_select(window, cx)),
            );
        }
        root
    }
}

fn main() {
    let mut choice = ThemeChoice::System;
    let mut lang = system_language();
    let mut reduced_flag = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--light" => choice = ThemeChoice::Light,
            "--dark" => choice = ThemeChoice::Dark,
            "--system" => choice = ThemeChoice::System,
            "--ru" => lang = Lang::Ru,
            "--en" => lang = Lang::En,
            "--reduced" => reduced_flag = true,
            other => eprintln!("unknown argument: {other}"),
        }
    }
    application().run(move |cx: &mut App| {
        install_tab_cycle(cx);
        apply_system_motion(cx);
        if reduced_flag {
            cx.set_reduce_motion(true);
        }

        let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), gpui::px(sizes::WINDOW_H)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("anvil-gpui — меню".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
                ..Default::default()
            },
            move |_window, cx| cx.new(|cx| MenusView::with(cx, choice, lang)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
