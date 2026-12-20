//! Витрина опубликованных компонентов набора `anvil-gpui` (§7
//! `docs/GPUI-KIT.md`) как библиотека: [`open_gallery`] открывает витрину
//! отдельным окном в уже запущенном приложении GPUI — event loop не
//! перезапускается, корень окна один [`GalleryView`]. Бинарь-пример
//! (`src/main.rs`) только разбирает флаги командной строки и зовёт ту же
//! функцию.
//!
//! Страница «Компоненты» — каждый опубликованный компонент в доступных
//! состояниях (покой, наведение и фокус даёт сам компонент, нажато,
//! недоступно, ошибка); страница «Движение» — шкала и кривые `motion`
//! вживую и при выключенном движении. Только реальные компоненты набора:
//! исходники виджетов здесь не копируются. Сцены (порядок на странице):
//! палитра, текст (включая баннер и пустое состояние), кнопки, выбор
//! (включая ползунок), навигация, чипы и знаки, ввод (поля, строки полей,
//! подсказки клавиш, поле сочетания, именованное поле с ошибкой),
//! диалоги (`Dialog`/`ConfirmDialog`/`PromptDialog`), меню (длинное у
//! нижнего края открывается вверх, `gallery-long-trigger`), раздельная
//! кнопка и `Select`, ход работы, тосты, значки.
//!
//! Изоляция настроек от приложения-вызывающего:
//!
//! - тема и язык приходят копией в [`GallerySettings`] и живут только в
//!   состоянии этого окна (`GalleryView::choice`/`lang`); шапка витрины
//!   меняет их только здесь: свои поля ввода перекрашиваются тем же
//!   обработчиком, заголовок меняется у этого окна. Глобальные
//!   `set_language`/`set_accent` витрина не зовёт никогда.
//! - закрытие окна выбрасывает вид и его подписки; обратно приложению
//!   ничего не пишется. Единственное глобальное, что трогает GPUI, —
//!   флаг `reduce_motion`: открытие сохраняет прежнее значение и ставит
//!   эффективное из настроек, а `App::on_window_closed` по закрытию
//!   витрины восстанавливает прежнее (и снимает пометку «открыто» ради
//!   следующего открытия).
//!
//! Подключение у вызывающего (бинарь shell вызывает это из пункта меню
//! и из палитры; сама библиотека event loop не запускает):
//!
//! ```text
//! // в обработчике меню/палитры, app уже запущено:
//! gpui_kit_gallery::open_gallery(cx, gpui_kit_gallery::GallerySettings::default())
//!     .detach_and_log_err(cx);
//! // закрыть программно, если витрина открыта:
//! gpui_kit_gallery::close_gallery(cx);
//! ```
//!
//! Повторное открытие при уже открытой витрине окно не плодит: оно
//! находится поиском корня [`GalleryView`] среди окон приложения и
//! активируется, а вызывающему возвращается готовый `Ok(handle)`.
//! Возвращённую задачу надо detached-ить (`detach_and_log_err`),
//! иначе отброшенная задача отменит запрос окна.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use anvil_gpui::a11y::{FocusNext, FocusPrev, button_semantics, focus_ring, tab_stop_handle};
use anvil_gpui::buttons::{Button, IconButton};
use anvil_gpui::choice::{Segmented, SegmentedOption, TabOption, Tabs};
use anvil_gpui::icons::{Icon, speaker};
use anvil_gpui::input::TextInput;
use anvil_gpui::menu::{
    Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, MenuState, focus_edge_item_scrolled, menu_width,
};
use anvil_gpui::motion::{self, Curve, Motion, Step, apply_system_motion_now};
use anvil_gpui::palette::{Accent, Palette};
use anvil_gpui::rows::ListRow;
use anvil_gpui::select::{Select, SelectOption, focus_open_item};
use anvil_gpui::split_button::{SplitActivation, SplitButton};
use anvil_gpui::{
    Badge, Banner, CardTitle, Chain, ChainNode, ConfirmDialog, Dialog, DialogState, Dot, EmptyState, ErrorLine,
    FieldRow, HotkeyField, ItemMark, Kbd, KbdCombo, KeyHints, Lang, LiveDot, MarkStack, Mono, NamedTextField, NavItem,
    NavRowOption, NavRows, Note, Progress, PromptDialog, ResultMark, RunningChip, SectionLabel, SidePanel, Skeleton,
    Slider, SliderState, SourceChip, Spinner, StatusBar, Switch, ThemeChoice, Title, ToastId, Toasts, Toggle, Tone,
    TopBar, TypingDots, WarningLine, install_key_guard, key_hints_name, prompt_text_ready, sizes, system_language, tr,
    typography,
};
use gpui::prelude::*;
use gpui::{
    App, Context, Div, ElementId, Entity, EntityInputHandler, FocusHandle, KeyDownEvent, Role, ScrollHandle, Task,
    WeakEntity, Window, WindowBounds, WindowOptions, div, px,
};
fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Локальная пара RU/EN для подписей самой витрины (не словарь набора).
fn loc(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

// ─── Размеры сцен ────────────────────────────────────────────────────────────

const BUTTON_COUNT: usize = 5; // четыре вида + недоступная
const ICON_BUTTON_COUNT: usize = 3;
const SLOT_COUNT: usize = BUTTON_COUNT + ICON_BUTTON_COUNT;
const SEG_OPTIONS: usize = 3;
const FULL_OPTIONS: usize = 3;
const NAV_TABS: usize = 4; // последняя отключена
const ROWS: usize = 3; // последняя отключена
const SHORT_ENTRIES: usize = 8; // с двумя разделителями
const LONG_ITEMS: usize = 14; // видно 10, дальше прокрутка
const SPLIT_ENTRIES: usize = 4;
const SELECT_OPTIONS: usize = 14;
const FRACTIONS: [f32; 3] = [0.0, 0.5, 1.0];
const FRACTION_IDS: [&str; 3] = ["fraction-0", "fraction-50", "fraction-100"];
const FRACTION_NAMES: [&str; 3] = ["0%", "50%", "100%"];

const PROJECTS: &[&str] = &[
    "Проект Альфа",
    "Проект Бета",
    "Gamma Service",
    "Проект Дельта",
    "Echo Bot",
    "Проект Омега",
    "Zeta Tool",
    "Проект Сигма",
];

type Counters = Rc<RefCell<CountState>>;
type WeakSlot = Rc<RefCell<Option<WeakEntity<GalleryView>>>>;

#[derive(Default)]
struct CountState {
    plain_changes: u32,
    search_changes: u32,
    disabled_changes: u32,
    plain_submits: u32,
    search_submits: u32,
    query: String,
}

fn counters_for(counters: &Counters, weak_slot: &WeakSlot) -> (Counters, WeakSlot) {
    (Rc::clone(counters), Rc::clone(weak_slot))
}

fn notify_parent(slot: &WeakSlot, cx: &mut App) {
    if let Some(weak) = slot.borrow().as_ref() {
        let _ = weak.update(cx, |_this, cx| cx.notify());
    }
}

fn filtered(query: &str) -> Vec<&'static str> {
    let needle = query.to_lowercase();
    PROJECTS.iter().copied().filter(|p| needle.is_empty() || p.to_lowercase().contains(&needle)).collect()
}

// ─── Вид ─────────────────────────────────────────────────────────────────────

/// Корень окна витрины: единственный вид, который открывает
/// [`open_gallery`]; поля приватны — наружу вид только через ручки окна.
pub struct GalleryView {
    choice: ThemeChoice,
    appearance: Option<gpui::Subscription>,
    lang: Lang,
    page: usize, // 0 — компоненты, 1 — движение
    reduced: bool,
    motion_manual: bool, // флаг/кнопка старше системного перечитывания при активации
    frames: u64,
    activation: Option<gpui::Subscription>,
    scroll: ScrollHandle,
    // Шапка и страницы
    focus_page_tabs: Vec<FocusHandle>,
    focus_ring_demo: FocusHandle,
    ring_presses: u32,
    focus_theme_light: FocusHandle,
    focus_theme_system: FocusHandle,
    focus_theme_dark: FocusHandle,
    focus_ru: FocusHandle,
    focus_en: FocusHandle,
    // Текст и индикаторы — без своих остановок; кнопки — со счётчиками
    counts: [u32; SLOT_COUNT],
    button_last: Option<usize>,
    focus_buttons: Vec<FocusHandle>,
    // Выбор
    switch_on: bool,
    toggle_on: bool,
    toggle_bare_on: bool,
    motion_switch_on: bool,
    segmented_value: usize,
    full_value: usize,
    focus_switch: FocusHandle,
    focus_toggle: FocusHandle,
    focus_toggle_bare: FocusHandle,
    focus_motion_switch: FocusHandle,
    focus_motion_restart: FocusHandle,
    focus_segmented: Vec<FocusHandle>,
    focus_full: Vec<FocusHandle>,
    // Навигация
    nav_tab: usize,
    selected_row: Option<usize>,
    row_presses: [u32; ROWS],
    nav_item_selected: usize,
    nav_item_activations: u32,
    nav_rows_last: Option<usize>,
    nav_rows_activations: u32,
    focus_nav_tabs: Vec<FocusHandle>,
    focus_rows: Vec<FocusHandle>,
    focus_row_icons: Vec<FocusHandle>,
    focus_nav_items: Vec<FocusHandle>,
    focus_nav_rows: Vec<FocusHandle>,
    focus_side_pages: Vec<FocusHandle>,
    focus_panel_items: Vec<FocusHandle>,
    panel_selected: usize,
    // Поля
    plain: Entity<TextInput>,
    search: Entity<TextInput>,
    disabled_field: Entity<TextInput>,
    named_field: NamedTextField,
    counters: Counters,
    focus_search: FocusHandle,
    // Чипы и ползунок
    focus_running_chip: FocusHandle,
    focus_running_chip_bare: FocusHandle,
    running_presses: u32,
    focus_hotkey_free: FocusHandle,
    focus_hotkey_busy: FocusHandle,
    hotkey_presses: u32,
    slider_value: f32,
    slider_state: SliderState,
    focus_slider: FocusHandle,
    // Меню, раздельная кнопка, выбор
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
    focus_gear: FocusHandle,
    focus_long_trigger: FocusHandle,
    focus_split_main: FocusHandle,
    focus_split_arrow: FocusHandle,
    focus_split_off_main: FocusHandle,
    focus_split_off_arrow: FocusHandle,
    focus_select: FocusHandle,
    focus_empty_select: FocusHandle,
    focus_short_items: Vec<FocusHandle>,
    focus_long_items: Vec<FocusHandle>,
    focus_split_items: Vec<FocusHandle>,
    focus_select_items: Vec<FocusHandle>,
    focus_short_container: FocusHandle,
    focus_long_container: FocusHandle,
    focus_split_container: FocusHandle,
    focus_select_container: FocusHandle,
    focus_empty_select_container: FocusHandle,
    // Ход работы и движение
    fraction: f32,
    focus_fractions: Vec<FocusHandle>,
    focus_reduced: FocusHandle,
    // Тосты
    toasts: Toasts,
    sticky_toast: Option<ToastId>,
    toast_task: Option<Task<()>>,
    focus_toast_plain: FocusHandle,
    focus_toast_error: FocusHandle,
    focus_toast_sticky: FocusHandle,
    focus_toast_multi: FocusHandle,
    focus_toast_long: FocusHandle,
    focus_toast_dismiss: FocusHandle,
    // Диалоги
    show_settings: bool,
    settings_state: DialogState,
    _guard_settings: gpui::Subscription,
    show_delete: bool,
    delete_state: DialogState,
    _guard_delete: gpui::Subscription,
    delete_task: Option<Task<()>>,
    delete_count: u32,
    show_prompt: bool,
    prompt_state: DialogState,
    _guard_prompt: gpui::Subscription,
    prompt_field: Entity<TextInput>,
    prompt_text: Rc<RefCell<String>>,
    prompt_done: Option<String>,
    dialog_result: String,
    focus_open_settings: FocusHandle,
    focus_open_delete: FocusHandle,
    focus_open_prompt: FocusHandle,
    focus_settings_close: FocusHandle,
    focus_settings_toggle: FocusHandle,
    focus_delete_close: FocusHandle,
    focus_delete_cancel: FocusHandle,
    focus_delete_confirm: FocusHandle,
    focus_prompt_input: FocusHandle,
    focus_prompt_close: FocusHandle,
    focus_prompt_cancel: FocusHandle,
    focus_prompt_confirm: FocusHandle,
}

impl GalleryView {
    #[allow(clippy::too_many_lines)]
    fn with(
        cx: &mut Context<Self>,
        choice: ThemeChoice,
        lang: Lang,
        page: usize,
        reduced_override: Option<bool>,
        weak_slot: WeakSlot,
        counters: Counters,
    ) -> Self {
        let palette0 = Palette::new(choice.is_dark_in(cx), Accent::default());
        let taps = |cx: &mut Context<Self>, n: usize| (0..n).map(|_| tab_stop_handle(cx)).collect::<Vec<_>>();
        let item_handles = |cx: &mut Context<Self>, n: usize| (0..n).map(|_| cx.focus_handle()).collect::<Vec<_>>();

        let focus_plain = tab_stop_handle(cx);
        let focus_search = tab_stop_handle(cx);
        let focus_disabled = tab_stop_handle(cx);
        let plain = {
            let (c1, w1) = counters_for(&counters, &weak_slot);
            let (c2, w2) = counters_for(&counters, &weak_slot);
            cx.new(|_cx| {
                TextInput::new(palette0, tr(lang, "Название проекта"), focus_plain)
                    .element_id(ElementId::from("gallery-plain"))
                    .placeholder(tr(lang, "Введите название"))
                    .on_change(move |_v, _w, cx| {
                        c1.borrow_mut().plain_changes += 1;
                        notify_parent(&w1, cx);
                    })
                    .on_submit(move |_v, _w, cx| {
                        c2.borrow_mut().plain_submits += 1;
                        notify_parent(&w2, cx);
                    })
            })
        };
        let search = {
            let (c1, w1) = counters_for(&counters, &weak_slot);
            let (c2, w2) = counters_for(&counters, &weak_slot);
            cx.new(|_cx| {
                TextInput::search(
                    palette0,
                    tr(lang, "Поиск проектов"),
                    tr(lang, "Найти проект…"),
                    tr(lang, "Очистить поиск"),
                    focus_search.clone(),
                )
                .element_id(ElementId::from("gallery-search"))
                .shortcut(&["Ctrl", "K"])
                .on_change(move |value, _w, cx| {
                    let mut state = c1.borrow_mut();
                    state.search_changes += 1;
                    state.query = value.to_owned();
                    drop(state);
                    notify_parent(&w1, cx);
                })
                .on_submit(move |_v, _w, cx| {
                    c2.borrow_mut().search_submits += 1;
                    notify_parent(&w2, cx);
                })
            })
        };
        let disabled_field = {
            let (c1, w1) = counters_for(&counters, &weak_slot);
            cx.new(|_cx| {
                TextInput::new(palette0, tr(lang, "Поле недоступно"), focus_disabled)
                    .element_id(ElementId::from("gallery-disabled"))
                    .value("Проект Гамма")
                    .disabled(true)
                    .on_change(move |_v, _w, cx| {
                        c1.borrow_mut().disabled_changes += 1;
                        notify_parent(&w1, cx);
                    })
            })
        };

        // Именованное поле настроек: моноширинный путь с рамкой ошибки.
        let named_field = NamedTextField::new(
            cx,
            palette0,
            ElementId::from("gallery-named-field"),
            loc(lang, "Путь к сборке", "Build path"),
            tab_stop_handle(cx),
            true,
            true,
            "C:\\build\\output",
        );

        // Поле prompt: настоящая сущность TextInput; текст — в общий холдер,
        // вид будит on_change через слабый слот (подписку поля не вешаем:
        // Enter ведёт диалог один раз).
        let prompt_text: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));
        let focus_prompt_input = tab_stop_handle(cx);
        let prompt_field = {
            let shared = Rc::clone(&prompt_text);
            let slot = Rc::clone(&weak_slot);
            cx.new(|_cx| {
                TextInput::new(palette0, tr(lang, "Название проекта"), focus_prompt_input.clone())
                    .element_id(ElementId::from("gallery-prompt-input"))
                    .placeholder(tr(lang, "Введите название"))
                    .on_change(move |value, _w, cx| {
                        *shared.borrow_mut() = value.to_owned();
                        notify_parent(&slot, cx);
                    })
            })
        };
        let settings_state = DialogState::new();
        let guard_settings = install_key_guard(settings_state.clone(), cx);
        let delete_state = DialogState::new();
        let guard_delete = install_key_guard(delete_state.clone(), cx);
        let prompt_state = DialogState::new();
        let guard_prompt = install_key_guard(prompt_state.clone(), cx);

        let focus_gear = tab_stop_handle(cx);
        let focus_long_trigger = tab_stop_handle(cx);
        let focus_split_main = tab_stop_handle(cx);
        let focus_split_arrow = tab_stop_handle(cx);
        let focus_split_off_main = tab_stop_handle(cx);
        let focus_split_off_arrow = tab_stop_handle(cx);
        let focus_select = tab_stop_handle(cx);
        let focus_empty_select = tab_stop_handle(cx);
        let mut short = MenuState::new();
        short.bind_trigger_focus(focus_gear.clone());
        let mut long = MenuState::new();
        long.bind_trigger_focus(focus_long_trigger.clone());
        let mut split_menu = MenuState::new();
        split_menu.bind_trigger_focus(focus_split_arrow.clone());
        let mut split_off_menu = MenuState::new();
        split_off_menu.bind_trigger_focus(focus_split_off_arrow.clone());
        let mut select_state = MenuState::new();
        select_state.bind_trigger_focus(focus_select.clone());
        let mut empty_select_state = MenuState::new();
        empty_select_state.bind_trigger_focus(focus_empty_select.clone());

        GalleryView {
            choice,
            appearance: None,
            lang,
            page,
            reduced: reduced_override.unwrap_or_else(|| cx.reduce_motion()),
            motion_manual: reduced_override.is_some(),
            frames: 0,
            activation: None,
            scroll: ScrollHandle::new(),
            focus_page_tabs: taps(cx, 2),
            focus_ring_demo: tab_stop_handle(cx),
            ring_presses: 0,
            focus_theme_light: tab_stop_handle(cx),
            focus_theme_system: tab_stop_handle(cx),
            focus_theme_dark: tab_stop_handle(cx),
            focus_ru: tab_stop_handle(cx),
            focus_en: tab_stop_handle(cx),
            counts: [0; SLOT_COUNT],
            button_last: None,
            focus_buttons: taps(cx, SLOT_COUNT),
            switch_on: false,
            toggle_on: false,
            toggle_bare_on: true,
            motion_switch_on: true,
            segmented_value: 0,
            full_value: 0,
            focus_switch: tab_stop_handle(cx),
            focus_toggle: tab_stop_handle(cx),
            focus_toggle_bare: tab_stop_handle(cx),
            focus_motion_switch: tab_stop_handle(cx),
            focus_motion_restart: tab_stop_handle(cx),
            focus_segmented: taps(cx, SEG_OPTIONS),
            focus_full: taps(cx, FULL_OPTIONS),
            nav_tab: 0,
            selected_row: None,
            row_presses: [0; ROWS],
            nav_item_selected: 0,
            nav_item_activations: 0,
            nav_rows_last: None,
            nav_rows_activations: 0,
            focus_nav_tabs: taps(cx, NAV_TABS),
            focus_rows: taps(cx, ROWS),
            focus_row_icons: taps(cx, ROWS),
            focus_nav_items: taps(cx, 3),
            focus_nav_rows: taps(cx, 4),
            focus_side_pages: taps(cx, 2),
            focus_panel_items: taps(cx, 2),
            panel_selected: 0,
            plain,
            search,
            disabled_field,
            named_field,
            counters,
            focus_search,
            focus_running_chip: tab_stop_handle(cx),
            focus_running_chip_bare: tab_stop_handle(cx),
            running_presses: 0,
            focus_hotkey_free: tab_stop_handle(cx),
            focus_hotkey_busy: tab_stop_handle(cx),
            hotkey_presses: 0,
            slider_value: 0.45,
            slider_state: SliderState::new(),
            focus_slider: tab_stop_handle(cx),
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
            focus_gear,
            focus_long_trigger,
            focus_split_main,
            focus_split_arrow,
            focus_split_off_main,
            focus_split_off_arrow,
            focus_select,
            focus_empty_select,
            focus_short_items: item_handles(cx, SHORT_ENTRIES),
            focus_long_items: item_handles(cx, LONG_ITEMS),
            focus_split_items: item_handles(cx, SPLIT_ENTRIES),
            focus_select_items: item_handles(cx, SELECT_OPTIONS),
            focus_short_container: cx.focus_handle(),
            focus_long_container: cx.focus_handle(),
            focus_split_container: cx.focus_handle(),
            focus_select_container: cx.focus_handle(),
            focus_empty_select_container: cx.focus_handle(),
            fraction: 0.5,
            focus_fractions: taps(cx, FRACTIONS.len()),
            focus_reduced: tab_stop_handle(cx),
            toasts: Toasts::new(),
            sticky_toast: None,
            toast_task: None,
            focus_toast_plain: tab_stop_handle(cx),
            focus_toast_error: tab_stop_handle(cx),
            focus_toast_sticky: tab_stop_handle(cx),
            focus_toast_multi: tab_stop_handle(cx),
            focus_toast_long: tab_stop_handle(cx),
            focus_toast_dismiss: tab_stop_handle(cx),
            show_settings: false,
            settings_state,
            _guard_settings: guard_settings,
            show_delete: false,
            delete_state,
            _guard_delete: guard_delete,
            delete_task: None,
            delete_count: 0,
            show_prompt: false,
            prompt_state,
            _guard_prompt: guard_prompt,
            prompt_field,
            prompt_text,
            prompt_done: None,
            dialog_result: "—".to_owned(),
            focus_open_settings: tab_stop_handle(cx),
            focus_open_delete: tab_stop_handle(cx),
            focus_open_prompt: tab_stop_handle(cx),
            focus_settings_close: tab_stop_handle(cx),
            focus_settings_toggle: tab_stop_handle(cx),
            focus_delete_close: tab_stop_handle(cx),
            focus_delete_cancel: tab_stop_handle(cx),
            focus_delete_confirm: tab_stop_handle(cx),
            focus_prompt_input,
            focus_prompt_close: tab_stop_handle(cx),
            focus_prompt_cancel: tab_stop_handle(cx),
            focus_prompt_confirm: tab_stop_handle(cx),
        }
    }

    fn palette(&self, window: &gpui::Window) -> Palette {
        Palette::new(self.choice.is_dark_in_window(window), Accent::default())
    }

    fn set_theme(&mut self, choice: ThemeChoice, cx: &mut Context<Self>) {
        self.choice = choice;
        let palette = Palette::new(choice.is_dark_in(cx), Accent::default());
        for field in [&self.plain, &self.search, &self.disabled_field, &self.prompt_field] {
            field.update(cx, |field, cx| field.set_palette(palette, cx));
        }
        self.named_field.set_palette(palette, cx);
        cx.notify();
    }

    fn set_lang(&mut self, lang: Lang, window: &mut Window, cx: &mut Context<Self>) {
        self.lang = lang;
        window.set_window_title(loc(lang, "anvil-gpui — витрина", "anvil-gpui — gallery"));
        self.plain.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Название проекта"), tr(lang, "Введите название"), cx);
        });
        self.search.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Поиск проектов"), tr(lang, "Найти проект…"), cx);
            field.set_clear_name(tr(lang, "Очистить поиск"), cx);
        });
        self.disabled_field.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Поле недоступно"), "", cx);
        });
        self.prompt_field.update(cx, |field, cx| {
            field.set_localization(tr(lang, "Название проекта"), tr(lang, "Введите название"), cx);
        });
        self.named_field.set_localization(loc(lang, "Путь к сборке", "Build path"), "C:\\build\\output", cx);
        cx.notify();
    }

    fn set_reduced(&mut self, reduced: bool, cx: &mut Context<Self>) {
        self.reduced = reduced;
        self.motion_manual = true;
        cx.set_reduce_motion(reduced);
        cx.notify();
    }

    fn press_button(&mut self, index: usize, cx: &mut Context<Self>) {
        self.counts[index] += 1;
        self.button_last = Some(index);
        cx.notify();
    }

    fn on_root_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let mods = &event.keystroke.modifiers;
        if event.keystroke.key == "k" && (mods.control || mods.platform) && self.page == 0 {
            self.focus_search.focus(window, cx);
        }
    }

    fn on_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let forward = match event.keystroke.key.as_str() {
            "down" | "arrowdown" => true,
            "up" | "arrowup" => false,
            _ => return,
        };
        let current = (0..ROWS).find(|i| self.focus_rows[*i].is_focused(window)).or(self.selected_row);
        let enabled = |i: usize| i != ROWS - 1;
        let next = match current {
            None => {
                let rows: Vec<usize> = (0..ROWS).filter(|i| enabled(*i)).collect();
                if forward { rows.first().copied() } else { rows.last().copied() }
            }
            Some(start) => (1..=ROWS).find_map(|d| {
                let i = if forward { (start + d) % ROWS } else { (start + ROWS - d % ROWS) % ROWS };
                enabled(i).then_some(i)
            }),
        };
        if let Some(next) = next {
            self.focus_rows[next].focus(window, cx);
            self.selected_row = Some(next);
            cx.notify();
        }
    }

    /// Единый таймер конца ухода всех меню витрины (фаза `LEAVE`).
    fn schedule_finish(&mut self, cx: &mut Context<Self>) {
        if Motion::reduced(cx) {
            self.short.finish_close();
            self.long.finish_close();
            self.split_menu.finish_close();
            self.select_state.finish_close();
            return;
        }
        let (g_short, g_long, g_split, g_select) = (
            self.short.generation(),
            self.long.generation(),
            self.split_menu.generation(),
            self.select_state.generation(),
        );
        let delay = motion::duration(motion::LEAVE);
        let view = cx.entity().downgrade();
        let app = cx.to_async();
        app.spawn(async move |cx| {
            cx.background_executor().timer(delay).await;
            let _ = view.update(cx, |this, cx| {
                if this.short.generation() == g_short {
                    this.short.finish_close();
                }
                if this.long.generation() == g_long {
                    this.long.finish_close();
                }
                if this.split_menu.generation() == g_split {
                    this.split_menu.finish_close();
                }
                if this.select_state.generation() == g_select {
                    this.select_state.finish_close();
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn close_others(&mut self, cx: &mut Context<Self>) {
        self.short.begin_close();
        self.long.begin_close();
        self.split_menu.begin_close();
        self.select_state.begin_close();
        self.schedule_finish(cx);
    }

    fn toggle_short(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.short.is_open() {
            self.short.begin_close();
            self.schedule_finish(cx);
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
        }
        cx.notify();
    }

    fn toggle_long(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.long.is_open() {
            self.long.begin_close();
            self.schedule_finish(cx);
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
        }
        cx.notify();
    }

    fn activate_short(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.last = short_label(self.lang, index);
        self.activations += 1;
        self.short.begin_close();
        self.short.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    fn activate_long(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_profile = index;
        self.last = profile_name(self.lang, index);
        self.activations += 1;
        self.long.begin_close();
        self.long.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    fn split_begin_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.split_menu.begin_close();
        self.split_menu.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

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

    fn split_toggled(&mut self, activation: SplitActivation, window: &mut Window, cx: &mut Context<Self>) {
        match activation {
            SplitActivation::Close => self.split_begin_close(window, cx),
            SplitActivation::OpenFirst => self.split_open(true, window, cx),
            SplitActivation::OpenLast => self.split_open(false, window, cx),
            SplitActivation::Mouse | SplitActivation::Keyboard => {
                if self.split_menu.is_open() {
                    self.split_begin_close(window, cx);
                } else if matches!(activation, SplitActivation::Keyboard) {
                    self.split_open(true, window, cx);
                } else {
                    self.short.begin_close();
                    self.long.begin_close();
                    self.select_state.begin_close();
                    self.schedule_finish(cx);
                    self.split_menu.set_open(true);
                }
            }
        }
        cx.notify();
    }

    fn split_chosen(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.split_selected = index;
        self.last = profile_name(self.lang, index);
        self.activations += 1;
        self.split_begin_close(window, cx);
    }

    fn toggle_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.select_state.is_open() {
            self.select_state.begin_close();
            self.schedule_finish(cx);
        } else {
            self.close_others(cx);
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

    fn change_select(&mut self, value: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.select_value = value;
        self.activations += 1;
        let options = select_options(self.lang);
        self.last = options
            .iter()
            .find(|o| *o.value() == value)
            .map(|o| o.label_text().to_string())
            .unwrap_or_else(|| "—".into());
        self.select_state.begin_close();
        self.select_state.return_focus(window, cx);
        self.schedule_finish(cx);
        cx.notify();
    }

    fn arm_toasts(&mut self, cx: &mut Context<Self>) {
        self.toast_task = None;
        if let Some(delay) = self.toasts.next_transition_in(Instant::now()) {
            self.toast_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(delay).await;
                let _ = this.update(cx, |this, cx| {
                    this.toasts.tick(Instant::now());
                    cx.notify();
                    this.arm_toasts(cx);
                });
            }));
        }
    }

    fn push_toast(&mut self, text: &'static str, tone: Tone, cx: &mut Context<Self>) {
        self.toasts.push(text, tone);
        self.arm_toasts(cx);
        cx.notify();
    }

    fn push_sticky(&mut self, text: &'static str, tone: Tone, cx: &mut Context<Self>) {
        if let Some(old) = self.sticky_toast.take() {
            self.toasts.dismiss(old);
        }
        self.sticky_toast = self.toasts.push_sticky(text, tone);
        self.arm_toasts(cx);
        cx.notify();
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings_state.open(window, cx);
        self.show_settings = true;
        cx.notify();
    }

    fn open_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_state.open(window, cx);
        self.show_delete = true;
        cx.notify();
    }

    fn cancel_delete(&mut self, cx: &mut Context<Self>) {
        self.show_delete = false;
        self.dialog_result = loc(self.lang, "Удаление отменено", "Delete cancelled").to_owned();
        cx.notify();
    }

    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog_result = loc(self.lang, "Удаление выполняется…", "Deleting…").to_owned();
        self.delete_state.set_busy(true);
        let state = self.delete_state.clone();
        let handle = window.window_handle();
        self.delete_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1200)).await;
            let _ = cx.update_window(handle, |_root, window, app| state.complete(window, app));
            let _ = this.update(cx, |this, cx| {
                this.show_delete = false;
                this.dialog_result = loc(this.lang, "Проект удалён", "Project deleted").to_owned();
                this.delete_count += 1;
                this.delete_task = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn open_prompt(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.prompt_state.open(window, cx);
        self.prompt_done = None;
        let field = self.prompt_field.clone();
        let handle = window.window_handle();
        cx.spawn(async move |_this, cx| {
            let _ = cx.update_window(handle, |_root, window, app| {
                field.update(app, |field, cx| field.set_value("", window, cx));
            });
        })
        .detach();
        self.show_prompt = true;
        cx.notify();
    }

    fn cancel_prompt(&mut self, cx: &mut Context<Self>) {
        self.show_prompt = false;
        self.dialog_result = loc(self.lang, "Переименование отменено", "Rename cancelled").to_owned();
        cx.notify();
    }

    fn confirm_prompt(&mut self, cx: &mut Context<Self>) {
        let name = self.prompt_text.borrow().trim().to_owned();
        self.dialog_result = format!("{}: {name}", loc(self.lang, "Готово", "Done"));
        self.prompt_done = Some(name);
        self.show_prompt = false;
        cx.notify();
    }

    fn focus_next(&mut self, _: &FocusNext, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_next(cx);
    }

    fn focus_prev(&mut self, _: &FocusPrev, window: &mut Window, cx: &mut Context<Self>) {
        window.focus_prev(cx);
    }
}

// ─── Демонстрационные данные и подписи ───────────────────────────────────────

fn profile_name(lang: Lang, index: usize) -> String {
    if lang == Lang::Ru { format!("Профиль {}", index + 1) } else { format!("Profile {}", index + 1) }
}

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

fn short_label(lang: Lang, index: usize) -> String {
    match short_entries(lang).get(index) {
        Some(MenuEntry::Item(item)) => item.label_text().to_string(),
        _ => "—".to_owned(),
    }
}

fn long_entries(lang: Lang, selected: usize) -> Vec<MenuEntry> {
    (0..LONG_ITEMS)
        .map(|i| MenuEntry::item(MenuItem::check(profile_name(lang, i), i == selected).disabled(i == 7)))
        .collect()
}

fn split_entries(lang: Lang, selected: usize) -> Vec<MenuEntry> {
    (0..SPLIT_ENTRIES).map(|i| MenuEntry::item(MenuItem::check(profile_name(lang, i), i == selected))).collect()
}

fn select_options(lang: Lang) -> Vec<SelectOption<usize>> {
    (0..SELECT_OPTIONS)
        .map(|i| {
            let name = if i == 12 {
                loc(
                    lang,
                    "Профиль тринадцатый, с очень длинным названием, которое не помещается в поле выбора",
                    "Profile thirteen, with a very long name that does not fit in the field",
                )
                .to_owned()
            } else {
                profile_name(lang, i)
            };
            SelectOption::new(i, name).disabled(i == 3)
        })
        .collect()
}

fn menu_word(lang: Lang, state: &MenuState) -> &'static str {
    if state.is_open() {
        tr(lang, "Открыто")
    } else if state.is_closing() {
        tr(lang, "Уход")
    } else {
        tr(lang, "Закрыто")
    }
}

fn button_name(lang: Lang, index: usize) -> &'static str {
    match index {
        0 => tr(lang, "Сохранить"),
        1 => tr(lang, "Отмена"),
        2 => tr(lang, "Подробнее"),
        3 => tr(lang, "Удалить"),
        4 => tr(lang, "Недоступна"),
        5 => tr(lang, "Обновить"),
        6 => tr(lang, "Настройки"),
        _ => tr(lang, "Поиск"),
    }
}

/// Имя кнопки-значка для диктора. Видимая подсказка и строка результата
/// остаются короткой `button_name`: только шестерёнка получает уточнение,
/// иначе в дереве три разные кнопки «Настройки» не различить (п.2 аудита).
fn icon_button_name(lang: Lang, index: usize) -> &'static str {
    match index {
        6 => loc(lang, "Настройки — кнопка-значок в разделе «Кнопки»", "Settings — icon button in the Buttons section"),
        _ => button_name(lang, index),
    }
}

/// Пара (имя для диктора, подпись на экране) одной сцены витрины. Подпись
/// короткая и прежняя; имя уточняет место действия, чтобы одинаковые слова
/// разных сцен («Обзор» в пяти местах) диктор различал. Проверка 4.3 —
/// `tools/check_a11y_tree.py` по настоящему дереву плюс тест внизу файла.
fn pair(
    lang: Lang,
    aria_ru: &'static str,
    aria_en: &'static str,
    visible_ru: &'static str,
    visible_en: &'static str,
) -> (&'static str, &'static str) {
    (loc(lang, aria_ru, aria_en), loc(lang, visible_ru, visible_en))
}

/// Вкладки страниц в шапке (`gallery-pages`).
fn page_tab_pair(lang: Lang, index: usize) -> (&'static str, &'static str) {
    match index {
        0 => pair(lang, "Компоненты — вкладка в шапке", "Components — header tab", "Компоненты", "Components"),
        _ => pair(lang, "Движение — вкладка в шапке", "Motion — header tab", "Движение", "Motion"),
    }
}

/// Те же страницы строками боковой панели (`gallery-side-pages`).
fn side_page_pair(lang: Lang, index: usize) -> (&'static str, &'static str) {
    match index {
        0 => pair(
            lang,
            "Компоненты — строка в боковой панели",
            "Components — side-panel row",
            "Компоненты",
            "Components",
        ),
        _ => pair(lang, "Движение — строка в боковой панели", "Motion — side-panel row", "Движение", "Motion"),
    }
}

/// Сегменты «Выбор из трёх» (`gallery-segmented`).
fn segmented_pair(lang: Lang, index: usize) -> (&'static str, &'static str) {
    match index {
        0 => pair(lang, "Обзор — сегмент «Выбор из трёх»", "Overview — choice-of-three segment", "Обзор", "Overview"),
        1 => pair(lang, "Задачи — сегмент «Выбор из трёх»", "Tasks — choice-of-three segment", "Задачи", "Tasks"),
        _ => pair(
            lang,
            "Ресурсы — сегмент «Выбор из трёх»",
            "Resources — choice-of-three segment",
            "Ресурсы",
            "Resources",
        ),
    }
}

/// Вкладки навигации (`gallery-nav-tabs`, первые три; четвёртая отключена).
fn nav_tab_pair(lang: Lang, index: usize) -> (&'static str, &'static str) {
    match index {
        0 => pair(lang, "Обзор — вкладка навигации", "Overview — navigation tab", "Обзор", "Overview"),
        1 => pair(lang, "Задачи — вкладка навигации", "Tasks — navigation tab", "Задачи", "Tasks"),
        _ => pair(lang, "Ресурсы — вкладка навигации", "Resources — navigation tab", "Ресурсы", "Resources"),
    }
}

/// Пункты `NavItem` (`gallery-nav-item`).
fn nav_item_pair(lang: Lang, index: usize) -> (&'static str, &'static str) {
    match index {
        0 => pair(lang, "Обзор — пункт навигации", "Overview — navigation item", "Обзор", "Overview"),
        1 => pair(lang, "Задачи — пункт навигации", "Tasks — navigation item", "Задачи", "Tasks"),
        _ => pair(lang, "Журнал (недоступен)", "Journal (unavailable)", "Журнал (недоступен)", "Journal (unavailable)"),
    }
}

/// Те же пункты в демо-панели (`gallery-panel-item`).
fn panel_item_pair(lang: Lang, index: usize) -> (&'static str, &'static str) {
    match index {
        0 => pair(lang, "Обзор — пункт в панели демо", "Overview — demo-panel item", "Обзор", "Overview"),
        _ => pair(lang, "Задачи — пункт в панели демо", "Tasks — demo-panel item", "Задачи", "Tasks"),
    }
}

/// Строка «Обзор» блока `NavRows` pages.
fn pages_overview_pair(lang: Lang) -> (&'static str, &'static str) {
    pair(lang, "Обзор — строка навигации", "Overview — navigation row", "Обзор", "Overview")
}

/// Кнопка секции «Диалоги», открывающая диалог настроек.
fn open_settings_name(lang: Lang) -> &'static str {
    loc(lang, "Настройки — открыть диалог настроек", "Settings — open the settings dialog")
}

/// Кнопка-значок шестерёнки, открывающая короткое меню.
fn gear_menu_name(lang: Lang) -> &'static str {
    loc(lang, "Настройки — открыть короткое меню", "Settings — open the short menu")
}

/// Узлы цепочки сцены «Чипы и знаки»: все четыре состояния набора.
fn chain_nodes() -> [ChainNode; 4] {
    [ChainNode::Running, ChainNode::Starting, ChainNode::Stopped, ChainNode::Crashed]
}

/// Имя цепочки для диктора: слова узлов по порядку, смысл не только цветом.
fn chain_name(lang: Lang) -> String {
    let words = chain_nodes().iter().map(|node| node.name(lang)).collect::<Vec<_>>().join(", ");
    format!("{}: {words}", loc(lang, "Цепочка состояний", "State chain"))
}

/// Имя чипа «Запущено» для диктора: с хвостом времени и без него — разные имена.
fn running_chip_a11y_name(lang: Lang, with_tail: bool) -> &'static str {
    match (lang, with_tail) {
        (Lang::Ru, true) => "Lantern 2:14 — чип запущенного, сцена «Чипы и знаки»",
        (Lang::Ru, false) => "Lantern — чип запущенного без времени, сцена «Чипы и знаки»",
        (Lang::En, true) => "Lantern 2:14 — running chip, \"Chips and marks\" scene",
        (Lang::En, false) => "Lantern — running chip without a tail, \"Chips and marks\" scene",
    }
}

/// Имя кнопки поля сочетания: свободно/занято — разные имена, статус рядом текстом.
fn hotkey_button_name(lang: Lang, free: bool) -> &'static str {
    match (lang, free) {
        (Lang::Ru, true) => "Изменить сочетание Control + Alt + T, свободно",
        (Lang::Ru, false) => "Изменить сочетание Control + K, занято",
        (Lang::En, true) => "Change the Control + Alt + T shortcut, free",
        (Lang::En, false) => "Change the Control + K shortcut, busy",
    }
}

fn step_what(lang: Lang, step: &Step) -> &'static str {
    match (lang, step.name) {
        (_, "PRESS") => loc(lang, "нажатие: до 0.97", "press: down to 0.97"),
        (_, "HOVER") => loc(lang, "подсветка под курсором", "hover highlight"),
        (_, "STATE") => loc(lang, "смена состояния, диалог, меню", "state change, dialog, menu"),
        (_, "LEAVE") => loc(lang, "уход диалога, меню, всплывающего", "dialog/menu/popup leave"),
        (_, "LAYOUT") => loc(lang, "баннер, сворачивание, ползунок вкладок", "banner, collapse, tab slider"),
        (_, "ENTER") => loc(lang, "появление строки списка", "list row appearance"),
        (_, "GRAPH") => loc(lang, "новая точка графика, масштаб", "new graph point, scale"),
        (_, "SHAKE") => loc(lang, "встряска при ошибке", "shake on error"),
        (_, "CHECK") => loc(lang, "галочка результата", "result check"),
        (_, "FLASH") => loc(lang, "вспышка изменившегося", "changed highlight flash"),
        (_, "EMPHASIS") => loc(lang, "«Подключено»: дымка в кольцо", "\"Connected\": haze into a ring"),
        (_, "WAVE") => loc(lang, "волна после «Подключено»", "wave after \"Connected\""),
        (_, "SPIN") => loc(lang, "оборот дуги ожидания", "spinner arc turn"),
        (_, "SPIN_SLOW") => loc(lang, "оборот дуги переподключения", "reconnect arc turn"),
        (_, "GATHER") => loc(lang, "кольца стягиваются", "rings gather"),
        (_, "BLINK") => loc(lang, "мигание звена «идёт»", "\"running\" link blink"),
        (_, "SHIMMER") => loc(lang, "блик скелетона", "skeleton shimmer"),
        (_, "PING") => loc(lang, "кольцо живой точки", "live dot ring"),
        _ => loc(lang, "точки «печатает»", "\"typing\" dots"),
    }
}

// ─── Каркас страницы ─────────────────────────────────────────────────────────

fn section(palette: Palette, id: &'static str, title: &'static str, children: Vec<gpui::AnyElement>) -> Div {
    let mut card = div()
        .flex()
        .flex_col()
        .gap(px(sizes::GAP_Y))
        .p(px(sizes::CARD_PAD))
        .rounded(px(sizes::RADIUS_CARD))
        .bg(col(palette.card))
        .border_1()
        .border_color(col(palette.border))
        .child(SectionLabel::new(palette, id, title));
    for child in children {
        card = card.child(child);
    }
    card
}

fn row(children: Vec<gpui::AnyElement>) -> Div {
    let mut r = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
    for child in children {
        r = r.child(child);
    }
    r
}

/// Полоса 260×6 для демо адаптеров `Motion`: заливка по доле `fraction` (0..1).
fn motion_bar(palette: &Palette, fraction: f32) -> Div {
    let fill = (fraction.clamp(0.0, 1.0) * 260.0).round();
    div()
        .w(px(260.0))
        .h(px(sizes::PROGRESS_TRACK_H))
        .rounded_full()
        .bg(col(palette.border))
        .child(div().w(px(fill)).h_full().rounded_full().bg(col(palette.accent)))
}

fn note_text(palette: &Palette, text: impl Into<gpui::SharedString>) -> Div {
    div()
        .font(typography::NOTE.font())
        .text_size(typography::NOTE.size_px())
        .text_color(col(palette.weak))
        .child(text.into())
}

impl Render for GalleryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.appearance.is_none() {
            self.appearance = Some(anvil_gpui::observe_system_theme(cx, window, |view| view.choice));
        }
        self.frames += 1;
        let frames = self.frames;
        if let Ok(path) = std::env::var("ANVIL_GPUI_A11Y_DUMP")
            && let Some(json) = window.debug_a11y_tree_json()
        {
            let _ = std::fs::write(&path, json);
        }
        if self.activation.is_none() {
            self.activation = Some(cx.observe_window_activation(window, |this, window, cx| {
                // Ручной выбор (флаг --reduced или кнопка) старше системного:
                // перечитывание при активации его не сбрасывает.
                if window.is_window_active() && !this.motion_manual {
                    apply_system_motion_now(cx);
                }
            }));
        }
        let palette = self.palette(window);
        let lang = self.lang;

        // Шапка на настоящем TopBar набора: заголовок в неподвижном leading,
        // вкладки страниц — в гибком center (сжимается первым при сужении),
        // тема и язык — в неподвижном trailing. Роли и имени у самой полосы
        // своих остановок Tab нет — только у элементов слотов.
        let viewport_w = f32::from(window.viewport_size().width);
        let header = TopBar::new(palette, "gallery-top-bar", loc(lang, "Шапка окна", "Window header"))
            .leading(
                div()
                    .truncate()
                    .font(typography::SCREEN_TITLE.font())
                    .text_size(typography::SCREEN_TITLE.size_px())
                    .text_color(col(palette.text))
                    .child(loc(lang, "Витрина anvil-gpui", "anvil-gpui gallery").to_owned()),
            )
            .center(
                Tabs::new(
                    palette,
                    "gallery-pages",
                    loc(lang, "Страницы витрины", "Gallery pages"),
                    vec![
                        TabOption::new(page_tab_pair(lang, 0).0).label(page_tab_pair(lang, 0).1),
                        TabOption::new(page_tab_pair(lang, 1).0).label(page_tab_pair(lang, 1).1),
                    ],
                    self.page,
                )
                .focus_handles(self.focus_page_tabs.clone())
                .on_select(cx, |this, index, _w, cx| {
                    this.page = index;
                    cx.notify();
                }),
            )
            .trailing(
                div()
                    .flex_none()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .child(
                        Segmented::new(
                            palette,
                            "gallery-theme",
                            tr(lang, "Тема"),
                            vec![
                                SegmentedOption::new(ThemeChoice::System, tr(lang, "Система")),
                                SegmentedOption::new(ThemeChoice::Light, tr(lang, "Светлая")),
                                SegmentedOption::new(ThemeChoice::Dark, tr(lang, "Тёмная")),
                            ],
                            self.choice,
                        )
                        .focus_handles(vec![
                            self.focus_theme_system.clone(),
                            self.focus_theme_light.clone(),
                            self.focus_theme_dark.clone(),
                        ])
                        .on_change(cx, |this, choice, _w, cx| this.set_theme(choice, cx)),
                    )
                    .child(
                        Segmented::new(
                            palette,
                            "gallery-lang",
                            tr(lang, "Язык"),
                            vec![SegmentedOption::new(Lang::Ru, "RU"), SegmentedOption::new(Lang::En, "EN")],
                            self.lang,
                        )
                        .focus_handles(vec![self.focus_ru.clone(), self.focus_en.clone()])
                        .on_change(cx, |this, l, w, cx| this.set_lang(l, w, cx)),
                    ),
            )
            .available_width(viewport_w);

        let body: Div = if self.page == 0 { self.components_page(window, cx) } else { self.motion_page(window, cx) };

        let body_scroll = div()
            .id("gallery-body-scroll")
            .flex_1()
            .min_w(px(0.0))
            .min_h(px(0.0))
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .child(body);

        // Боковая панель каркаса: страницы тем же NavRows, второй парой
        // ручек; панель ужимается до доступной ширины окна, а не выдавливает край.
        let side_panel = SidePanel::new(palette, "gallery-side-panel", loc(lang, "Панель страниц", "Pages panel"))
            .available_width(viewport_w)
            .content(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(sizes::GAP_Y))
                    .child(SectionLabel::new(palette, "gallery-side-label", loc(lang, "Страницы", "Pages")))
                    .child(
                        NavRows::new(
                            palette,
                            "gallery-side-pages",
                            vec![
                                NavRowOption::new(side_page_pair(lang, 0).0)
                                    .label(side_page_pair(lang, 0).1)
                                    .icon(Icon::Tiles),
                                NavRowOption::new(side_page_pair(lang, 1).0)
                                    .label(side_page_pair(lang, 1).1)
                                    .icon(Icon::Play),
                            ],
                        )
                        .focus_handles(self.focus_side_pages.clone())
                        .on_activate(cx, |this, index, _w, cx| {
                            this.page = index;
                            cx.notify();
                        }),
                    )
                    .child(note_text(
                        &palette,
                        loc(
                            lang,
                            "Та же пара страниц — второй вход: панель и шапка делят состояние.",
                            "The same pair of pages — a second entry: panel and header share the state.",
                        ),
                    )),
            );
        let body_row = div().flex().flex_row().flex_1().min_h(px(0.0)).w_full().child(side_panel).child(body_scroll);

        // Строка состояния на настоящем StatusBar: ведущий слот гибкий
        // (сжимается первым), версия — в неподвижном trailing.
        let status = StatusBar::new(palette, "gallery-status-bar", loc(lang, "Строка состояния", "Status bar"))
            .leading(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .font(typography::NOTE.font())
                    .text_size(typography::NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(format!(
                        "{}: {} · {}: {} · {}: {} · {}: {}",
                        tr(lang, "Последняя активация"),
                        self.last,
                        loc(lang, "Меню", "Menu"),
                        menu_word(lang, &self.short),
                        loc(lang, "Анимации", "Animations"),
                        if self.reduced {
                            tr(lang, "Включить анимации")
                        } else {
                            tr(lang, "Остановить анимации")
                        },
                        tr(lang, "Кадры"),
                        frames
                    )),
            )
            .trailing(Mono::decorative(palette, format!("anvil-gpui {}", env!("CARGO_PKG_VERSION"))))
            .available_width(viewport_w);

        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(col(palette.bg))
            .font(typography::BODY.font())
            .text_size(typography::BODY.size_px())
            .on_action(cx.listener(Self::focus_next))
            .on_action(cx.listener(Self::focus_prev))
            .on_key_down(cx.listener(Self::on_root_key))
            .child(header)
            .child(body_row)
            .child(status);

        // Слои меню — как в примере меню: подложка только пока открыто.
        if self.short.is_open() {
            root = root.child(MenuScrim::new("gallery-short-scrim").on_dismiss(cx, |this, w, cx| {
                this.closes += 1;
                this.short.begin_close();
                this.short.return_focus(w, cx);
                this.schedule_finish(cx);
                cx.notify();
            }));
        }
        if self.short.is_visible() {
            let entries = short_entries(lang);
            root = root.child(
                Menu::new(palette, "gallery-short-menu", tr(lang, "Действия"), entries.clone())
                    .open(self.short.is_open())
                    .closing(self.short.is_closing())
                    .generation(self.short.generation())
                    .anchor_bounds(self.short.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .scroll_handle(self.short.scroll_handle())
                    .focus_handles(self.focus_short_items.clone())
                    .container_focus(self.focus_short_container.clone())
                    .trigger_focus(self.focus_gear.clone())
                    .on_activate(cx, |this, index, w, cx| this.activate_short(index, w, cx))
                    .on_close(cx, |this, _w, cx| {
                        this.closes += 1;
                        this.short.begin_close();
                        this.schedule_finish(cx);
                        cx.notify();
                    }),
            );
        }
        if self.long.is_open() {
            root = root.child(MenuScrim::new("gallery-long-scrim").on_dismiss(cx, |this, w, cx| {
                this.closes += 1;
                this.long.begin_close();
                this.long.return_focus(w, cx);
                this.schedule_finish(cx);
                cx.notify();
            }));
        }
        if self.long.is_visible() {
            let entries = long_entries(lang, self.selected_profile);
            root = root.child(
                Menu::new(palette, "gallery-long-menu", tr(lang, "Профили"), entries.clone())
                    .open(self.long.is_open())
                    .closing(self.long.is_closing())
                    .generation(self.long.generation())
                    .anchor_bounds(self.long.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .max_visible_rows(10)
                    .scroll_handle(self.long.scroll_handle())
                    .focus_handles(self.focus_long_items.clone())
                    .container_focus(self.focus_long_container.clone())
                    .trigger_focus(self.focus_long_trigger.clone())
                    .on_activate(cx, |this, index, w, cx| this.activate_long(index, w, cx))
                    .on_close(cx, |this, _w, cx| {
                        this.closes += 1;
                        this.long.begin_close();
                        this.schedule_finish(cx);
                        cx.notify();
                    }),
            );
        }
        if self.split_menu.is_open() {
            root = root.child(MenuScrim::new("gallery-split-scrim").on_dismiss(cx, |this, w, cx| {
                this.closes += 1;
                this.split_begin_close(w, cx);
            }));
        }
        if self.split_menu.is_visible() {
            let entries = split_entries(lang, self.split_selected);
            root = root.child(
                Menu::new(palette, "gallery-split-menu", tr(lang, "Другие профили…"), entries.clone())
                    .open(self.split_menu.is_open())
                    .closing(self.split_menu.is_closing())
                    .generation(self.split_menu.generation())
                    .anchor_bounds(self.split_menu.anchor())
                    .align(MenuAlign::End)
                    .width(menu_width(window, 240.0, &entries))
                    .scroll_handle(self.split_menu.scroll_handle())
                    .focus_handles(self.focus_split_items.clone())
                    .container_focus(self.focus_split_container.clone())
                    .trigger_focus(self.focus_split_arrow.clone())
                    .on_activate(cx, |this, index, w, cx| this.split_chosen(index, w, cx))
                    .on_close(cx, |this, _w, cx| {
                        this.closes += 1;
                        this.split_menu.begin_close();
                        this.schedule_finish(cx);
                        cx.notify();
                    }),
            );
        }
        if self.select_state.is_open() {
            root = root.child(MenuScrim::new("gallery-select-scrim").on_dismiss(cx, |this, w, cx| {
                this.select_state.begin_close();
                this.select_state.return_focus(w, cx);
                this.schedule_finish(cx);
                cx.notify();
            }));
        }

        root = root.child(self.toasts.layer(palette, lang));

        // Диалоги — верхним слоем поверх тостов и меню.
        if self.show_settings || self.settings_state.is_open() {
            let reduced_now = self.reduced;
            let settings_body = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(Note::new(
                    palette,
                    "gallery-dialog-settings-note",
                    loc(
                        lang,
                        "Настройки применяются сразу, без кнопки «Сохранить».",
                        "Settings apply immediately, with no Save button.",
                    ),
                ))
                .child(
                    Toggle::new(
                        palette,
                        "gallery-dialog-toggle",
                        loc(lang, "Меньше движения", "Reduce motion"),
                        reduced_now,
                    )
                    .label(loc(lang, "Меньше движения", "Reduce motion"))
                    .focus(self.focus_settings_toggle.clone())
                    .on_click(cx, move |this, _w, cx| {
                        let next = !this.reduced;
                        this.set_reduced(next, cx);
                    }),
                );
            root = root.child(
                Dialog::new(palette, lang, "gallery-settings", tr(lang, "Настройки"), 520.0)
                    .state(self.settings_state.clone())
                    .focus_close(self.focus_settings_close.clone())
                    .focus_cycle([self.focus_settings_toggle.clone()])
                    .initial_focus(self.focus_settings_toggle.clone())
                    .child(settings_body)
                    .on_close(cx, |this, _w, cx| {
                        this.show_settings = false;
                        this.dialog_result = loc(this.lang, "Настройки закрыты", "Settings closed").to_owned();
                        cx.notify();
                    }),
            );
        }
        if self.show_delete || self.delete_state.is_open() {
            root = root.child(
                ConfirmDialog::new(
                    palette,
                    lang,
                    "gallery-delete",
                    tr(lang, "Удалить проект?"),
                    tr(lang, "Удалить"),
                    true,
                )
                .state(self.delete_state.clone())
                .lines([tr(lang, "Проект будет удалён без корзины"), tr(lang, "Исходный код на диске останется")])
                .focus_close(self.focus_delete_close.clone())
                .focus_cancel(self.focus_delete_cancel.clone())
                .focus_confirm(self.focus_delete_confirm.clone())
                .on_cancel(cx, |this, _w, cx| this.cancel_delete(cx))
                .on_close(cx, |this, _w, cx| this.cancel_delete(cx))
                .on_confirm(cx, |this, w, cx| this.confirm_delete(w, cx)),
            );
        }
        if self.show_prompt || self.prompt_state.is_open() {
            let probe_field = self.prompt_field.clone();
            let can_submit = prompt_text_ready(&self.prompt_text.borrow());
            root = root.child(
                PromptDialog::new(
                    palette,
                    lang,
                    "gallery-prompt-dialog",
                    tr(lang, "Переименовать проект?"),
                    tr(lang, "Сохранить"),
                )
                .state(self.prompt_state.clone())
                .input(self.prompt_field.clone(), self.focus_prompt_input.clone())
                .composing_probe(move |window, cx| {
                    probe_field
                        .update(cx, |field, cx| field.marked_text_range(window, cx).is_some_and(|r| r.start != r.end))
                })
                .can_submit(can_submit)
                .focus_close(self.focus_prompt_close.clone())
                .focus_cancel(self.focus_prompt_cancel.clone())
                .focus_confirm(self.focus_prompt_confirm.clone())
                .on_cancel(cx, |this, _w, cx| this.cancel_prompt(cx))
                .on_close(cx, |this, _w, cx| this.cancel_prompt(cx))
                .on_confirm(cx, |this, _w, cx| this.confirm_prompt(cx)),
            );
        }
        root
    }
}

impl GalleryView {
    fn components_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let palette = self.palette(window);
        let lang = self.lang;
        let mut sections: Vec<Div> = Vec::new();

        // ── Основа: палитра ──
        {
            let mut swatches = div().flex().flex_row().flex_wrap().gap(px(sizes::GAP_X));
            let tokens: [(&str, gpui::Rgba); 8] = [
                ("bg", palette.bg),
                ("surface", palette.surface),
                ("card", palette.card),
                ("accent", palette.accent),
                ("accent_text", palette.accent_text),
                ("success", palette.success),
                ("warning", palette.warning),
                ("danger", palette.danger),
            ];
            for (name, color) in tokens {
                swatches = swatches.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(2.0))
                        .child(
                            div()
                                .w(px(56.0))
                                .h(px(24.0))
                                .rounded_md()
                                .bg(col(color))
                                .border_1()
                                .border_color(col(palette.border)),
                        )
                        .child(Mono::decorative(palette, name)),
                );
            }
            // Собственный чип витрины через `focus_ring` набора: кольцо 2 px
            // `accent_text` видно при фокусе с клавиатуры; вид принятых
            // модулей не меняется.
            let ring_name = loc(lang, "Кольцо фокуса (демо)", "Focus ring (demo)");
            let ring_chip =
                focus_ring(button_semantics(div().id("gallery-ring-demo"), ring_name, &self.focus_ring_demo), &palette)
                    .h(px(sizes::CONTROL_H))
                    .px_3()
                    .flex()
                    .items_center()
                    .rounded_md()
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .cursor_pointer()
                    .bg(col(palette.raised))
                    .font(typography::BODY.font())
                    .text_size(typography::BODY.size_px())
                    .text_color(col(palette.text))
                    .child(format!("{ring_name} · {}", self.ring_presses))
                    .on_click(cx.listener(|this, _event, _window, cx| {
                        this.ring_presses += 1;
                        cx.notify();
                    }));
            sections.push(section(palette, "gallery-palette-label", loc(lang, "Основа: палитра", "Foundation: palette"), vec![
                swatches.into_any_element(),
                row(vec![
                    ring_chip.into_any_element(),
                    note_text(&palette, loc(lang, "Tab до чипа — рамка 2 px accent_text.", "Tab to the chip — a 2px accent_text ring.")).into_any_element(),
                ])
                .into_any_element(),
                note_text(&palette, loc(lang, "19 токенов и 6 акцентов — по docs/STYLE.md; ошибки и смысл никогда не несёт один только цвет.", "19 tokens and 6 accents — per docs/STYLE.md; colour alone never carries meaning.")).into_any_element(),
            ]));
        }

        // ── Текст ──
        {
            let headings = row(vec![
                Title::new(palette, "gallery-title", loc(lang, "Витрина компонентов", "Component gallery"))
                    .label(loc(lang, "Витрина компонентов: заголовок экрана 24", "Component gallery: screen title 24"))
                    .truncate(true)
                    .into_any_element(),
            ]);
            let card = div()
                .flex_1()
                .min_w(px(240.0))
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .p(px(sizes::CARD_PAD))
                .rounded(px(sizes::RADIUS_CARD))
                .bg(col(palette.card))
                .border_1()
                .border_color(col(palette.border))
                .child(CardTitle::new(palette, "gallery-card-title", tr(lang, "Сборка"), Icon::Hammer))
                .child(Note::new(
                    palette,
                    "gallery-card-note",
                    tr(lang, "Карточка целиком: поля 16, заголовок со значком, пояснение под ним."),
                ))
                .child(Mono::new(palette, "gallery-hash", "3870f60"));
            let dialog_title = Title::dialog(palette, "gallery-dialog-title", tr(lang, "Выпустить Lantern?"));
            let text_block = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(Note::new(palette, "gallery-wrapped-note", tr(lang, "Пояснение к сборке: если компилятор сообщает, что не хватает места на диске E:, остановите сборку и освободите место — артефакты набор сам не удаляет, чужие файлы не трогает.")))
                .child(
                    div().w(px(320.0)).child(
                        Note::new(palette, "gallery-truncated-note", tr(lang, "Что произойдёт при выпуске"))
                            .label(tr(lang, "Сначала собираются все пакеты рабочей области, затем прогоняются тесты и линтер, и только после этого создаётся тег версии; если что-то упадёт, окно останется открытым и покажет ошибку целиком."))
                            .truncate(true),
                    ),
                )
                .child(
                    div().w(px(320.0)).child(
                        Mono::new(palette, "gallery-long-path", tr(lang, "Путь к файлу"))
                            .label("C:\\Сад\\Каталог\\ДлинноеНазвание\\Листья\\образец.rs")
                            .truncate(true),
                    ),
                )
                .child(row(vec![
                    Mono::new(palette, "gallery-version", "0.4.0").color(palette.text).into_any_element(),
                    KbdCombo::spoken(lang, palette, "gallery-save-keys", &["Ctrl", "S"]).into_any_element(),
                    Kbd::new(palette, "gallery-save-key", tr(lang, "Сохранить")).label("Ctrl+S").into_any_element(),
                ]));
            let state_block = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(row(vec![
                    Badge::new(palette, "gallery-badge-version", "0.4.0", Tone::Neutral).into_any_element(),
                    Badge::new(palette, "gallery-badge-new", tr(lang, "+4 коммита"), Tone::Accent).into_any_element(),
                    Badge::new(palette, "gallery-badge-ci", tr(lang, "CI пройден"), Tone::Success).into_any_element(),
                    Badge::new(palette, "gallery-badge-dirty", tr(lang, "Есть правки"), Tone::Warning)
                        .into_any_element(),
                    Badge::new(palette, "gallery-badge-failed", tr(lang, "CI упал"), Tone::Danger).into_any_element(),
                ]))
                .child(row(vec![
                    Dot::new(palette, "gallery-dot-running", tr(lang, "Запущено"), Tone::Success).into_any_element(),
                    Dot::decorative(palette, Tone::Warning).into_any_element(),
                    Note::new(palette, "gallery-read-note", tr(lang, "Состояние прочитано")).into_any_element(),
                ]))
                .child(
                    Banner::new(
                        palette,
                        "gallery-banner-update",
                        loc(lang, "Доступно обновление 0.5.0", "Update 0.5.0 available"),
                        Tone::Accent,
                        tr(lang, "Доступно обновление"),
                    )
                    .text(loc(lang, "Вышла новая версия 0.5.0", "Version 0.5.0 is available"))
                    .into_any_element(),
                )
                .child(
                    EmptyState::new(
                        palette,
                        "gallery-empty-projects",
                        loc(lang, "Проектов пока нет", "No projects yet"),
                        Icon::File,
                        loc(lang, "Проектов пока нет", "No projects yet"),
                    )
                    .text(loc(
                        lang,
                        "Добавьте папку с программой, чтобы она появилась здесь",
                        "Add a program folder to see it here",
                    ))
                    .into_any_element(),
                );
            sections.push(section(
                palette,
                "gallery-text-label",
                tr(lang, "Текст набора"),
                vec![
                    headings.into_any_element(),
                    row(vec![card.into_any_element(), dialog_title.into_any_element()]).into_any_element(),
                    text_block.into_any_element(),
                    state_block.into_any_element(),
                ],
            ));
        }

        // ── Кнопки ──
        {
            let mut text_row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
            let kinds = [
                anvil_gpui::Kind::Primary,
                anvil_gpui::Kind::Secondary,
                anvil_gpui::Kind::Ghost,
                anvil_gpui::Kind::Danger,
                anvil_gpui::Kind::Ghost,
            ];
            let ids = [
                "gallery-btn-save",
                "gallery-btn-cancel",
                "gallery-btn-more",
                "gallery-btn-delete",
                "gallery-btn-disabled",
            ];
            for (index, count) in self.counts.iter().take(BUTTON_COUNT).enumerate() {
                let name = button_name(lang, index);
                let label = format!("{name} · {count}");
                text_row = text_row.child(
                    Button::new(kinds[index], palette, ids[index], name)
                        .label(label)
                        .focus(self.focus_buttons[index].clone())
                        .disabled(index == BUTTON_COUNT - 1)
                        .on_click(cx, move |this, _w, cx| this.press_button(index, cx)),
                );
            }
            let mut icon_row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
            let icons = [Icon::Refresh, Icon::Gear, Icon::Search];
            let iids = ["gallery-icon-refresh", "gallery-icon-gear", "gallery-icon-search-disabled"];
            for (index, icon) in icons.iter().enumerate() {
                let slot = BUTTON_COUNT + index;
                icon_row = icon_row.child(
                    IconButton::new(palette, iids[index], *icon, icon_button_name(lang, slot))
                        .tooltip(button_name(lang, slot))
                        .focus(self.focus_buttons[slot].clone())
                        .disabled(index == ICON_BUTTON_COUNT - 1)
                        .on_click(cx, move |this, _w, cx| this.press_button(slot, cx)),
                );
            }
            let last_line = match self.button_last {
                Some(i) => format!(
                    "{}: {} ({} {})",
                    tr(lang, "Последняя активация"),
                    button_name(lang, i),
                    self.counts[i],
                    tr(lang, "нажатий")
                ),
                None => tr(lang, "Нажмите любую кнопку — здесь появится результат").to_owned(),
            };
            sections.push(section(
                palette,
                "gallery-buttons-label",
                tr(lang, "Кнопки"),
                vec![
                    text_row.into_any_element(),
                    note_text(&palette, tr(lang, "Кнопки-значки")).into_any_element(),
                    icon_row.into_any_element(),
                    note_text(&palette, last_line).into_any_element(),
                ],
            ));
        }

        // ── Выбор ──
        {
            let switch_row = row(vec![
                div()
                    .w(px(320.0))
                    .child(
                        Switch::new(palette, "gallery-switch", tr(lang, "Переключатель"), self.switch_on)
                            .focus(self.focus_switch.clone())
                            .on_click(cx, |this, _w, cx| {
                                this.switch_on = !this.switch_on;
                                cx.notify();
                            }),
                    )
                    .into_any_element(),
                div()
                    .w(px(320.0))
                    .child(
                        Switch::new(
                            palette,
                            "gallery-switch-off",
                            loc(lang, "Переключатель (недоступен)", "Switch (unavailable)"),
                            self.switch_on,
                        )
                        .disabled(true),
                    )
                    .into_any_element(),
                // Toggle рядом с Switch, но со своим id, ручкой и состоянием:
                // переключение независимо, в дереве у каждого своя пара имя+`aria_toggled`.
                Toggle::new(palette, "gallery-toggle", loc(lang, "Инвертировать", "Invert"), self.toggle_on)
                    .label(loc(lang, "Инвертировать", "Invert"))
                    .focus(self.focus_toggle.clone())
                    .on_click(cx, |this, _w, cx| {
                        this.toggle_on = !this.toggle_on;
                        cx.notify();
                    })
                    .into_any_element(),
                // Компактный Toggle без видимой подписи: дорожка одна, имя для
                // диктора обязательное и локализованное — из конструктора.
                Toggle::new(
                    palette,
                    "gallery-toggle-bare",
                    loc(lang, "Компактный переключатель без подписи", "Compact toggle without a label"),
                    self.toggle_bare_on,
                )
                .label("")
                .focus(self.focus_toggle_bare.clone())
                .on_click(cx, |this, _w, cx| {
                    this.toggle_bare_on = !this.toggle_bare_on;
                    cx.notify();
                })
                .into_any_element(),
                Toggle::new(
                    palette,
                    "gallery-toggle-off",
                    loc(lang, "Переключатель в строке (недоступен)", "Inline toggle (unavailable)"),
                    self.toggle_on,
                )
                .label(loc(lang, "Недоступен", "Unavailable"))
                .disabled(true)
                .into_any_element(),
            ]);
            let segmented = Segmented::new(
                palette,
                "gallery-segmented",
                loc(lang, "Выбор из трёх", "Choice of three"),
                vec![
                    SegmentedOption::new(0usize, segmented_pair(lang, 0).0).label(segmented_pair(lang, 0).1),
                    SegmentedOption::new(1usize, segmented_pair(lang, 1).0).label(segmented_pair(lang, 1).1),
                    SegmentedOption::new(2usize, segmented_pair(lang, 2).0)
                        .label(segmented_pair(lang, 2).1)
                        .disabled(true),
                ],
                self.segmented_value,
            )
            .focus_handles(self.focus_segmented.clone())
            .on_change(cx, |this, v, _w, cx| {
                this.segmented_value = v;
                cx.notify();
            });
            let available = (f32::from(window.viewport_size().width) - sizes::CONTENT_PAD_X * 2.0).max(0.0);
            let full = Segmented::new(
                palette,
                "gallery-segmented-full",
                tr(lang, "Во всю ширину"),
                vec![
                    SegmentedOption::new(
                        0usize,
                        tr(lang, "Автоматически определять тему оформления по текущей системе"),
                    ),
                    SegmentedOption::new(
                        1usize,
                        tr(lang, "Всегда показывать светлое оформление всего интерфейса программы"),
                    ),
                    SegmentedOption::new(
                        2usize,
                        tr(lang, "Всегда показывать тёмное оформление всего интерфейса программы"),
                    ),
                ],
                self.full_value,
            )
            .full(true)
            .available_width(available)
            .focus_handles(self.focus_full.clone())
            .on_change(cx, |this, v, _w, cx| {
                this.full_value = v;
                cx.notify();
            });
            let slider =
                Slider::new(palette, "gallery-slider-volume", tr(lang, "Громкость"), self.slider_value, 0.0..=1.0)
                    .quadratic(true)
                    .level(self.slider_value * 0.8)
                    .text(format!("{:.0}%", self.slider_value * 100.0))
                    .width(320.0)
                    .focus(self.focus_slider.clone())
                    .state(self.slider_state.clone())
                    .on_change(cx, |this, value, _w, cx| {
                        this.slider_value = value;
                        cx.notify();
                    });
            let slider_off =
                Slider::new(palette, "gallery-slider-off", tr(lang, "Недоступный ползунок"), 0.3, 0.0..=1.0)
                    .disabled(true)
                    .text("30%")
                    .width(320.0);
            sections.push(section(palette, "gallery-choice-label", loc(lang, "Выбор", "Choice"), vec![
                switch_row.into_any_element(),
                segmented.into_any_element(),
                note_text(&palette, loc(lang, "Во всю ширину: на узком окне сегменты встают столбиком. Switch, Toggle с подписью и компактный Toggle без подписи независимы.", "Full width: segments stack on a narrow window. Switch, the labelled Toggle and the compact bare Toggle are independent.")).into_any_element(),
                full.into_any_element(),
                note_text(&palette, loc(lang, "Ползунок: квадратичная шкала, уровень сигнала, стрелки/Page/Home/End и колесо в фокусе.", "Slider: quadratic scale, signal level, arrows/Page/Home/End and wheel while focused.")).into_any_element(),
                slider.into_any_element(),
                slider_off.into_any_element(),
            ]));
        }

        // ── Навигация ──
        {
            let tabs = Tabs::new(
                palette,
                "gallery-nav-tabs",
                tr(lang, "Навигация"),
                vec![
                    TabOption::new(nav_tab_pair(lang, 0).0).label(nav_tab_pair(lang, 0).1),
                    TabOption::new(nav_tab_pair(lang, 1).0).label(nav_tab_pair(lang, 1).1),
                    TabOption::new(nav_tab_pair(lang, 2).0).label(nav_tab_pair(lang, 2).1),
                    TabOption::new(tr(lang, "Журнал")).disabled(true),
                ],
                self.nav_tab,
            )
            .focus_handles(self.focus_nav_tabs.clone())
            .on_select(cx, |this, i, _w, cx| {
                this.nav_tab = i;
                cx.notify();
            });

            let row_names = [
                "Проект Альфа — очень длинное название службы, которое не помещается в строку",
                "Проект Бета",
                "Проект Гамма",
            ];
            let row_secondary = ["запущен · 2:14", "остановлен", "нет доступа"];
            let mut list = div().flex().flex_col().gap(px(sizes::GAP_Y)).on_key_down(cx.listener(Self::on_list_key));
            for index in 0..ROWS {
                let label = row_names[index];
                let full = format!("{label}, {}", row_secondary[index]);
                let list_row = ListRow::at(palette, ElementId::named_usize("gallery-row", index), full.clone())
                    .label(format!("{label} · {}", self.row_presses[index]))
                    .secondary(row_secondary[index])
                    .selected(self.selected_row == Some(index))
                    .disabled(index == ROWS - 1)
                    .focus(self.focus_rows[index].clone())
                    .tooltip(full)
                    .on_click(cx, move |this, _w, cx| {
                        this.selected_row = Some(index);
                        cx.notify();
                    });
                let icon = IconButton::at(
                    palette,
                    ElementId::named_usize("gallery-row-open", index),
                    Icon::Pencil,
                    format!("Открыть {label}"),
                )
                .focus(self.focus_row_icons[index].clone())
                .disabled(index == ROWS - 1)
                .on_click(cx, move |this, _w, cx| {
                    this.row_presses[index] += 1;
                    cx.notify();
                });
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .w_full()
                        .child(div().flex_1().min_w(px(0.0)).child(list_row))
                        .child(icon),
                );
            }
            // NavItem: свой id, тон точки, у второго — trailing «3» акцентом.
            let nav_item_names =
                [tr(lang, "Обзор"), tr(lang, "Задачи"), loc(lang, "Журнал (недоступен)", "Journal (unavailable)")];
            let nav_item_tones = [Tone::Success, Tone::Accent, Tone::Warning];
            let mut nav_items = div().flex().flex_col().gap(px(sizes::GAP_Y)).w(px(360.0));
            for index in 0..3 {
                let mut item = NavItem::at(
                    palette,
                    ElementId::named_usize("gallery-nav-item", index),
                    nav_item_pair(lang, index).0,
                    nav_item_tones[index],
                )
                .label(nav_item_names[index])
                .selected(self.nav_item_selected == index)
                .disabled(index == 2)
                .focus(self.focus_nav_items[index].clone());
                if index == 1 {
                    item = item.trailing("3", Tone::Accent);
                }
                let item = item.on_click(cx, move |this, _w, cx| {
                    this.nav_item_selected = index;
                    this.nav_item_activations += 1;
                    cx.notify();
                });
                nav_items = nav_items.child(item);
            }
            // NavRows «pages»: значки у всех строк, значение у первой и
            // третьей, третья отключена — стрелки/Home/End её пропускают,
            // активация ровно одна на нажатие (счётчик ниже).
            let page_rows = NavRows::new(
                palette,
                "pages",
                vec![
                    NavRowOption::new(loc(lang, "Настройки · Ctrl+,", "Settings · Ctrl+,"))
                        .label(tr(lang, "Настройки"))
                        .icon(Icon::Gear)
                        .value("Ctrl+,"),
                    NavRowOption::new(pages_overview_pair(lang).0).label(pages_overview_pair(lang).1).icon(Icon::File),
                    NavRowOption::new(format!("{} · 3", loc(lang, "Профили", "Profiles")))
                        .label(loc(lang, "Профили", "Profiles"))
                        .icon(Icon::Layers)
                        .value("3")
                        .disabled(true),
                    NavRowOption::new(loc(lang, "Горячие клавиши", "Keyboard shortcuts")).icon(Icon::Keyboard),
                ],
            )
            .focus_handles(self.focus_nav_rows.clone())
            .on_activate(cx, |this, index, _w, cx| {
                this.nav_rows_last = Some(index);
                this.nav_rows_activations += 1;
                cx.notify();
            });
            let nav_result = format!(
                "{}: {} · {}: {} · {}: {}",
                loc(lang, "NavItem", "NavItem"),
                self.nav_item_activations,
                loc(lang, "NavRows", "NavRows"),
                self.nav_rows_activations,
                loc(lang, "Строка", "Row"),
                self.nav_rows_last.map(|i| i.to_string()).unwrap_or_else(|| "—".into()),
            );
            sections.push(section(
                palette,
                "gallery-nav-label",
                tr(lang, "Навигация"),
                vec![
                    tabs.into_any_element(),
                    note_text(
                        &palette,
                        loc(
                            lang,
                            "Строки списка: стрелки ↑/↓ ходят по контейнеру и пропускают недоступную строку.",
                            "List rows: ↑/↓ move within the container and skip the unavailable row.",
                        ),
                    )
                    .into_any_element(),
                    list.into_any_element(),
                    note_text(
                        &palette,
                        loc(
                            lang,
                            "NavItem и блок переходов pages: стрелки ↑/↓ и Home/End пропускают отключённые.",
                            "NavItem and the pages block: ↑/↓ and Home/End skip disabled rows.",
                        ),
                    )
                    .into_any_element(),
                    nav_items.into_any_element(),
                    page_rows.into_any_element(),
                    note_text(&palette, nav_result).into_any_element(),
                    // Сжатие панели: заданной ширины 260 контейнер не даёт —
                    // панель ужимается ровно до доступной (200).
                    row(vec![
                        div()
                            .w(px(200.0))
                            .h(px(150.0))
                            .flex()
                            .flex_row()
                            .child(
                                SidePanel::new(palette, "gallery-panel-demo", loc(lang, "Панель демо", "Demo panel"))
                                    .available_width(200.0)
                                    .content(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(sizes::GAP_Y))
                                            .child(
                                                NavItem::at(
                                                    palette,
                                                    ElementId::named_usize("gallery-panel-item", 0),
                                                    panel_item_pair(lang, 0).0,
                                                    nav_item_tones[0],
                                                )
                                                .label(nav_item_names[0])
                                                .selected(self.panel_selected == 0)
                                                .focus(self.focus_panel_items[0].clone())
                                                .on_click(
                                                    cx,
                                                    move |this, _w, cx| {
                                                        this.panel_selected = 0;
                                                        this.nav_item_activations += 1;
                                                        cx.notify();
                                                    },
                                                ),
                                            )
                                            .child(
                                                NavItem::at(
                                                    palette,
                                                    ElementId::named_usize("gallery-panel-item", 1),
                                                    panel_item_pair(lang, 1).0,
                                                    nav_item_tones[1],
                                                )
                                                .label(nav_item_names[1])
                                                .trailing("3", Tone::Accent)
                                                .selected(self.panel_selected == 1)
                                                .focus(self.focus_panel_items[1].clone())
                                                .on_click(
                                                    cx,
                                                    move |this, _w, cx| {
                                                        this.panel_selected = 1;
                                                        this.nav_item_activations += 1;
                                                        cx.notify();
                                                    },
                                                ),
                                            ),
                                    ),
                            )
                            .into_any_element(),
                        note_text(
                            &palette,
                            loc(
                                lang,
                                "Панель сжата до доступной ширины 200 вместо заданных 260.",
                                "Panel compressed to the available 200 instead of the requested 260.",
                            ),
                        )
                        .into_any_element(),
                    ])
                    .into_any_element(),
                ],
            ));
        }

        // ── Чипы и знаки ──
        {
            let marks = row(vec![
                ItemMark::new(
                    palette,
                    "gallery-mark-16",
                    loc(lang, "Проект Альфа — знак 16", "Alpha project — mark 16"),
                    Some(Accent::VIOLET),
                    Icon::Hive,
                    16.0,
                )
                .into_any_element(),
                ItemMark::new(
                    palette,
                    "gallery-mark-28",
                    loc(lang, "Проект Бета — знак 28", "Beta project — mark 28"),
                    Some(Accent::BLUE),
                    Icon::Gear,
                    28.0,
                )
                .into_any_element(),
                ItemMark::new(
                    palette,
                    "gallery-mark-40",
                    loc(lang, "Проект Гамма — нейтральный знак 40", "Gamma project — neutral mark 40"),
                    None,
                    Icon::File,
                    40.0,
                )
                .into_any_element(),
                ItemMark::new(
                    palette,
                    "gallery-mark-56",
                    loc(lang, "Anvil — знак 56", "Anvil — mark 56"),
                    Some(Accent::AMBER),
                    Icon::Hive,
                    56.0,
                )
                .into_any_element(),
                ItemMark::decorative(palette, Some(Accent::VIOLET), Icon::Hive, 28.0).into_any_element(),
                note_text(
                    &palette,
                    loc(
                        lang,
                        "Знаки 16/28/40/56 и декоративный без узла.",
                        "Marks 16/28/40/56 and a decorative one with no node.",
                    ),
                )
                .into_any_element(),
            ]);
            let stack = MarkStack::new(
                palette,
                "gallery-mark-stack",
                loc(lang, "Стопка знаков: Hive, Gear, Rocket", "Mark stack: Hive, Gear, Rocket"),
                &[(Some(Accent::VIOLET), Icon::Hive), (None, Icon::Gear), (Some(Accent::AMBER), Icon::Rocket)],
                palette.card,
            );
            let source_chip = SourceChip::new(
                palette,
                "gallery-source-chip",
                loc(lang, "установлена 0.4.0", "installed 0.4.0"),
                tr(lang, "установлена"),
            )
            .mono("0.4.0");
            let source_bare = SourceChip::new(
                palette,
                "gallery-source-chip-bare",
                loc(lang, "не установлена", "not installed"),
                tr(lang, "не установлена"),
            );
            let running_chip = RunningChip::new(
                palette,
                "gallery-running-chip",
                running_chip_a11y_name(lang, true),
                Some(Accent::VIOLET),
                Icon::Hive,
                "Lantern",
            )
            .tail("2:14")
            .focus(self.focus_running_chip.clone())
            .on_click(cx, |this, _w, cx| {
                this.running_presses += 1;
                cx.notify();
            });
            let running_bare = RunningChip::new(
                palette,
                "gallery-running-chip-bare",
                running_chip_a11y_name(lang, false),
                Some(Accent::BLUE),
                Icon::Gear,
                "Gamma Service",
            )
            .focus(self.focus_running_chip_bare.clone())
            .on_click(cx, |this, _w, cx| {
                this.running_presses += 1;
                cx.notify();
            });
            let chain = Chain::at(palette, ElementId::from("gallery-chain"), chain_name(lang), &chain_nodes())
                .text(tr(lang, "2 из 4 работают"));
            let chips_result =
                format!("{}: {}", loc(lang, "Чипы запущенного нажато", "Running chips pressed"), self.running_presses);
            sections.push(section(
                palette,
                "gallery-chips-label",
                loc(lang, "Чипы и знаки", "Chips and marks"),
                vec![
                    marks.into_any_element(),
                    row(vec![stack.into_any_element(), source_chip.into_any_element(), source_bare.into_any_element()])
                        .into_any_element(),
                    row(vec![running_chip.into_any_element(), running_bare.into_any_element()]).into_any_element(),
                    chain.into_any_element(),
                    note_text(&palette, chips_result).into_any_element(),
                ],
            ));
        }

        // ── Поля ──
        {
            let state = self.counters.borrow();
            let (plain_changes, search_changes, disabled_changes, plain_submits, search_submits, query) = (
                state.plain_changes,
                state.search_changes,
                state.disabled_changes,
                state.plain_submits,
                state.search_submits,
                state.query.clone(),
            );
            drop(state);
            let plain_value = self.plain.read(cx).text_value().to_owned();
            let matches = filtered(&query);
            let mut results = div().flex().flex_col().gap(px(sizes::GAP_Y));
            if matches.is_empty() {
                results = results.child(note_text(&palette, tr(lang, "Ничего не найдено")));
            } else {
                for project in &matches {
                    results = results.child(
                        div()
                            .font(typography::BODY.font())
                            .text_size(typography::BODY.size_px())
                            .text_color(col(palette.text))
                            .child((*project).to_owned()),
                    );
                }
            }
            let counters_line = format!(
                "{}: {} · {}: {} · {}: {} · {}: {}/{}/{}",
                tr(lang, "Название проекта"),
                plain_changes,
                tr(lang, "Поиск проектов"),
                search_changes,
                tr(lang, "Поле недоступно"),
                disabled_changes,
                tr(lang, "Отправок"),
                plain_submits,
                search_submits,
                plain_submits + search_submits,
            );
            let hint_groups: &[(&[&str], &str)] = &[
                (&["Enter"], tr(lang, "запустить")),
                (&["Ctrl", "Enter"], tr(lang, "из кода")),
                (&["Ctrl", "K"], loc(lang, "палитра", "command palette")),
            ];
            let hotkey_line = format!(
                "{}: {}",
                loc(lang, "Кнопка поля сочетания нажата", "Hotkey-field button pressed"),
                self.hotkey_presses
            );
            let fields = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(note_text(&palette, tr(lang, "Название проекта")))
                .child(div().w(px(420.0)).child(self.plain.clone()))
                .child(Mono::decorative(palette, if plain_value.is_empty() { "—".to_owned() } else { plain_value }))
                .child(note_text(&palette, tr(lang, "Поиск проектов")))
                .child(div().w(px(420.0)).child(self.search.clone()))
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
                        .child(note_text(&palette, format!("{}: {}", tr(lang, "Подходит проектов"), matches.len())))
                        .child(results),
                )
                .child(note_text(&palette, tr(lang, "Поле недоступно")))
                .child(div().w(px(420.0)).child(self.disabled_field.clone()))
                .child(note_text(&palette, loc(lang, "Путь к сборке", "Build path")))
                .child(div().w(px(420.0)).child(self.named_field.clone()))
                .child(ErrorLine::new(
                    palette,
                    "gallery-field-error",
                    loc(lang, "Папки нет на диске E:", "Folder not found on drive E:"),
                ))
                .child(WarningLine::new(
                    palette,
                    "gallery-field-warning",
                    loc(lang, "Папка будет создана при сборке", "The build will create the folder"),
                ))
                .child(
                    FieldRow::new(palette, "gallery-field-row-branch", tr(lang, "Ветка"))
                        .child(Mono::decorative(palette, "main")),
                )
                .child(KeyHints::at(
                    palette,
                    ElementId::from("gallery-key-hints"),
                    key_hints_name(lang, hint_groups),
                    hint_groups,
                ))
                .child(
                    HotkeyField::new(
                        palette,
                        "gallery-hotkey-free",
                        hotkey_button_name(lang, true),
                        &["Ctrl", "Alt", "T"],
                    )
                    .change(tr(lang, "Изменить…"))
                    .focus(self.focus_hotkey_free.clone())
                    .on_click(cx, |this, _w, cx| {
                        this.hotkey_presses += 1;
                        cx.notify();
                    })
                    .status(true, tr(lang, "Свободно")),
                )
                .child(
                    HotkeyField::new(palette, "gallery-hotkey-busy", hotkey_button_name(lang, false), &["Ctrl", "K"])
                        .change(tr(lang, "Изменить…"))
                        .focus(self.focus_hotkey_busy.clone())
                        .on_click(cx, |this, _w, cx| {
                            this.hotkey_presses += 1;
                            cx.notify();
                        })
                        .status(false, loc(lang, "Занято палитрой", "Used by the command palette")),
                )
                .child(note_text(&palette, hotkey_line))
                .child(note_text(&palette, counters_line))
                .child(note_text(
                    &palette,
                    tr(lang, "Ctrl+K — фокус в поиск; Enter — отправить; Esc в поиске — очистить"),
                ));
            sections.push(section(palette, "gallery-fields-label", tr(lang, "Ввод"), vec![fields.into_any_element()]));
        }

        // ── Диалоги ──
        {
            let open_settings = Button::secondary(palette, "gallery-open-settings", open_settings_name(lang))
                .label(tr(lang, "Настройки"))
                .focus(self.focus_open_settings.clone())
                .on_click(cx, |this, w, cx| this.open_settings(w, cx));
            let open_delete = Button::danger(palette, "gallery-open-delete", tr(lang, "Удалить проект?"))
                .focus(self.focus_open_delete.clone())
                .on_click(cx, |this, w, cx| this.open_delete(w, cx));
            let open_prompt = Button::secondary(palette, "gallery-open-prompt", tr(lang, "Переименовать проект?"))
                .focus(self.focus_open_prompt.clone())
                .on_click(cx, |this, w, cx| this.open_prompt(w, cx));
            let result_line = format!(
                "{}: {} · {}: {} · {}",
                loc(lang, "Диалоги", "Dialogs"),
                self.dialog_result,
                loc(lang, "Удалено", "Deleted"),
                self.delete_count,
                self.prompt_done.clone().unwrap_or_else(|| "—".to_owned()),
            );
            sections.push(section(palette, "gallery-dialogs-label", loc(lang, "Диалоги", "Dialogs"), vec![
                row(vec![
                    open_settings.into_any_element(),
                    open_delete.into_any_element(),
                    open_prompt.into_any_element(),
                ])
                .into_any_element(),
                note_text(
                    &palette,
                    loc(
                        lang,
                        "Esc, крестик и щелчок мимо — отмена; в подтверждении написано, что произойдёт; prompt — ввод в диалоге настоящим полем.",
                        "Esc, close button and click-outside cancel; the confirmation says what will happen; prompt is input inside a dialog with the real field.",
                    ),
                )
                .into_any_element(),
                note_text(&palette, result_line).into_any_element(),
            ]));
        }

        // ── Меню, раздельная кнопка, выбор ──
        {
            let gear = div().on_children_prepainted(self.short.capture()).child(
                IconButton::new(palette, "gallery-gear-trigger", Icon::Gear, gear_menu_name(lang))
                    .tooltip(tr(lang, "Настройки"))
                    .focus(self.focus_gear.clone())
                    .on_click(cx, |this, w, cx| this.toggle_short(w, cx)),
            );
            let long_trigger = div().on_children_prepainted(self.long.capture()).child(
                Button::secondary(palette, "gallery-long-trigger", tr(lang, "Открыть длинное меню"))
                    .focus(self.focus_long_trigger.clone())
                    .on_click(cx, |this, w, cx| this.toggle_long(w, cx)),
            );
            let split_on =
                SplitButton::primary(palette, "gallery-split", tr(lang, "Запустить"), tr(lang, "Другие профили…"))
                    .icon(Some(Icon::Play))
                    .focus_main(self.focus_split_main.clone())
                    .focus_arrow(self.focus_split_arrow.clone())
                    .menu_state(&self.split_menu)
                    .on_primary(cx, |this, _w, cx| {
                        this.split_runs += 1;
                        this.last = format!("{} · {}", tr(this.lang, "Запустить"), this.split_runs);
                        cx.notify();
                    })
                    .on_toggle_menu(cx, |this, a, w, cx| this.split_toggled(a, w, cx));
            let split_off = SplitButton::secondary(
                palette,
                "gallery-split-off",
                tr(lang, "Запустить (недоступна)"),
                tr(lang, "Другие профили (недоступно)"),
            )
            .disabled(true)
            .focus_main(self.focus_split_off_main.clone())
            .focus_arrow(self.focus_split_off_arrow.clone())
            .menu_state(&self.split_off_menu);
            let select = div().on_children_prepainted(self.select_state.capture()).child(
                Select::new(
                    palette,
                    "gallery-profile-select",
                    "gallery-profile-select-list",
                    tr(lang, "Профиль"),
                    select_options(lang),
                    self.select_value,
                    260.0,
                )
                .focus(self.focus_select.clone())
                .item_focus_handles(self.focus_select_items.clone())
                .container_focus(self.focus_select_container.clone())
                .open(self.select_state.is_open())
                .closing(self.select_state.is_closing())
                .generation(self.select_state.generation())
                .scroll_handle(self.select_state.scroll_handle())
                .anchor_bounds(self.select_state.anchor())
                .on_toggle(cx, |this, w, cx| this.toggle_select(w, cx))
                .on_change(cx, |this, v, w, cx| this.change_select(v, w, cx))
                .on_close(cx, |this, _w, cx| {
                    this.closes += 1;
                    this.select_state.begin_close();
                    this.schedule_finish(cx);
                    cx.notify();
                }),
            );
            let empty_select = div().on_children_prepainted(self.empty_select_state.capture()).child(
                Select::new(
                    palette,
                    "gallery-empty-select",
                    "gallery-empty-select-list",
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
                .on_toggle(cx, |_this, _w, _cx| {}),
            );
            let result_line = format!(
                "{}: {} · {}: {} · {}: {} · {}: {} · {}: {}",
                tr(lang, "Последняя активация"),
                self.last,
                tr(lang, "Всего нажатий"),
                self.activations + self.split_runs,
                tr(lang, "Закрыто"),
                self.closes,
                tr(lang, "Длинное меню"),
                menu_word(lang, &self.long),
                tr(lang, "Профиль"),
                select_options(lang)
                    .iter()
                    .find(|o| *o.value() == self.select_value)
                    .map(|o| o.label_text().to_string())
                    .unwrap_or_else(|| "—".into()),
            );
            let menus_block = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(note_text(&palette, tr(lang, "Обычное меню у правого верхнего угла; длинное — у правого нижнего: внизу не помещается и открывается вверх, стрелки прокручивают список к сфокусированному пункту")))
                .child(row(vec![gear.into_any_element(), note_text(&palette, format!("{}: {}", tr(lang, "Действия"), menu_word(lang, &self.short))).into_any_element()]))
                .child(note_text(&palette, tr(lang, "Раздельная кнопка")))
                .child(row(vec![split_on.into_any_element(), split_off.into_any_element()]))
                .child(note_text(&palette, tr(lang, "Профиль")))
                .child(row(vec![select.into_any_element(), empty_select.into_any_element()]))
                .child(note_text(&palette, result_line))
                .child(div().w_full().flex().flex_row().justify_end().child(long_trigger));
            sections.push(section(
                palette,
                "gallery-menus-label",
                tr(lang, "Меню"),
                vec![menus_block.into_any_element()],
            ));
        }

        // ── Ход работы ──
        {
            let mut fraction_row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
            for (index, step) in FRACTIONS.iter().enumerate() {
                let selected = (self.fraction - step).abs() < f32::EPSILON;
                let button = if selected {
                    Button::primary(palette, FRACTION_IDS[index], FRACTION_NAMES[index])
                } else {
                    Button::secondary(palette, FRACTION_IDS[index], FRACTION_NAMES[index])
                }
                .focus(self.focus_fractions[index].clone())
                .on_click(cx, move |this, _w, cx| {
                    this.fraction = *step;
                    cx.notify();
                });
                fraction_row = fraction_row.child(button);
            }
            let progress_block = div()
                .flex()
                .flex_col()
                .gap(px(sizes::GAP_Y))
                .child(row(vec![
                    note_text(&palette, tr(lang, "Загрузка")).into_any_element(),
                    Progress::determinate(palette, "gallery-progress", tr(lang, "Загрузка"), self.fraction)
                        .width(260.0)
                        .into_any_element(),
                ]))
                .child(row(vec![
                    note_text(&palette, tr(lang, "Сборка")).into_any_element(),
                    Progress::indeterminate(palette, "gallery-progress-ind", tr(lang, "Сборка"))
                        .width(260.0)
                        .into_any_element(),
                ]))
                .child(row(vec![
                    Spinner::new(palette, "gallery-spinner", tr(lang, "Работа")).into_any_element(),
                    note_text(&palette, tr(lang, "Работа")).into_any_element(),
                    fraction_row.into_any_element(),
                    Mono::decorative(palette, format!("{:.0}%", self.fraction * 100.0)).into_any_element(),
                ]));
            sections.push(section(
                palette,
                "gallery-progress-label",
                tr(lang, "Ход работы"),
                vec![progress_block.into_any_element()],
            ));
        }

        // ── Тосты ──
        {
            let plain = Button::secondary(palette, "gallery-toast-plain", tr(lang, "Обычный тост"))
                .focus(self.focus_toast_plain.clone())
                .on_click(cx, move |this, _w, cx| this.push_toast(tr(lang, "Проект собран"), Tone::Success, cx));
            let error = Button::danger(palette, "gallery-toast-error", tr(lang, "Тост ошибки"))
                .focus(self.focus_toast_error.clone())
                .on_click(cx, move |this, _w, cx| this.push_toast(tr(lang, "Сборка упала"), Tone::Danger, cx));
            let sticky = Button::secondary(palette, "gallery-toast-sticky", tr(lang, "Постоянный тост"))
                .focus(self.focus_toast_sticky.clone())
                .on_click(cx, move |this, _w, cx| {
                    this.push_sticky(tr(lang, "Держится до закрытия"), Tone::Warning, cx)
                });
            let multi = Button::secondary(palette, "gallery-toast-multi", tr(lang, "Несколько подряд"))
                .focus(self.focus_toast_multi.clone())
                .on_click(cx, move |this, _w, cx| {
                    this.toasts.push(tr(lang, "Первый тост"), Tone::Neutral);
                    this.toasts.push(tr(lang, "Второй тост"), Tone::Accent);
                    this.toasts.push(tr(lang, "Третий тост"), Tone::Success);
                    this.arm_toasts(cx);
                    cx.notify();
                });
            let long = Button::secondary(palette, "gallery-toast-long", tr(lang, "Длинный тост"))
                .focus(self.focus_toast_long.clone())
                .on_click(cx, move |this, _w, cx| {
                    this.push_toast(tr(lang, "Длинное уведомление о завершении сборки: собрано 214 файлов из 301, тесты ещё идут, окно можно свернуть — уведомление останется здесь до конца своей жизни."), Tone::Neutral, cx);
                });
            let dismiss = Button::ghost(palette, "gallery-toast-dismiss", tr(lang, "Закрыть постоянное"))
                .focus(self.focus_toast_dismiss.clone())
                .on_click(cx, |this, _w, cx| {
                    if let Some(id) = this.sticky_toast.take() {
                        this.toasts.dismiss(id);
                    }
                    this.arm_toasts(cx);
                    cx.notify();
                });
            sections.push(section(
                palette,
                "gallery-toasts-label",
                tr(lang, "Оповещения"),
                vec![
                    row(vec![
                        plain.into_any_element(),
                        error.into_any_element(),
                        sticky.into_any_element(),
                        multi.into_any_element(),
                        long.into_any_element(),
                        dismiss.into_any_element(),
                    ])
                    .into_any_element(),
                ],
            ));
        }

        // ── Значки ──
        {
            let mut strip = div()
                .flex()
                .flex_row()
                .items_center()
                .flex_wrap()
                .gap(px(sizes::GAP_X))
                .child(note_text(&palette, tr(lang, "Динамик (speaker), уровень:")));
            for (id, label, level, muted) in [
                ("gallery-speaker-0", "0", 0.0f32, false),
                ("gallery-speaker-half", "0.5", 0.5, false),
                ("gallery-speaker-full", "1", 1.0, false),
                ("gallery-speaker-muted", tr(lang, "без звука"), 1.0, true),
            ] {
                let aria = if muted {
                    tr(lang, "speaker, без звука").to_owned()
                } else {
                    format!("{} {}", tr(lang, "speaker, уровень"), label)
                };
                strip = strip.child(
                    div()
                        .id(id)
                        .role(Role::Image)
                        .aria_label(aria)
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(sizes::GAP_X))
                        .child(speaker(px(sizes::ICON_BUTTON), palette.accent_text, level, muted))
                        .child(note_text(&palette, label.to_owned())),
                );
            }
            let mut grid = div().flex().flex_col().gap(px(sizes::GAP_Y));
            for chunk in Icon::ALL.chunks(6) {
                let mut cells = div().flex().flex_row().items_center().gap(px(sizes::GAP_X));
                for &icon in chunk {
                    cells = cells.child(
                        div()
                            .id(icon.name())
                            .role(Role::Image)
                            .aria_label(icon.name().to_owned())
                            .flex_1()
                            .min_w(px(0.0))
                            .h(px(sizes::CONTROL_H))
                            .px(px(6.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(sizes::GAP_X))
                            .rounded_md()
                            .bg(col(palette.card))
                            .child(icon.element(px(sizes::ICON_IN_CONTROL), palette.text))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .font(typography::BODY.font())
                                    .text_size(typography::SMALL.size_px())
                                    .text_color(col(palette.weak))
                                    .child(icon.name().to_owned()),
                            ),
                    );
                }
                for _ in chunk.len()..6 {
                    cells = cells.child(div().flex_1().min_w(px(0.0)));
                }
                grid = grid.child(cells);
            }
            sections.push(section(
                palette,
                "gallery-icons-label",
                tr(lang, "Значки набора — 58"),
                vec![strip.into_any_element(), grid.into_any_element()],
            ));
        }

        let mut page = div()
            .w_full()
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_SECTIONS))
            .bg(col(palette.bg));
        page = page.child(note_text(&palette, loc(lang, "Все опубликованные компоненты первого этапа в своих состояниях; недоступное не берёт фокус, ошибка не прячется в один только цвет. Диалоги — ниже на этой странице.", "Every published first-stage component in its states; unavailable controls never take focus, errors are never colour alone. Dialogs are further down this page.")));
        for sec in sections {
            page = page.child(sec);
        }
        page
    }

    fn motion_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let palette = self.palette(window);
        let lang = self.lang;

        let reduced_label = if self.reduced {
            tr(lang, "Включить анимации")
        } else {
            tr(lang, "Остановить анимации")
        };
        let reduced_button = if self.reduced {
            Button::primary(palette, "gallery-reduced-toggle", reduced_label)
        } else {
            Button::secondary(palette, "gallery-reduced-toggle", reduced_label)
        }
        .focus(self.focus_reduced.clone())
        .on_click(cx, |this, _w, cx| {
            let next = !this.reduced;
            this.set_reduced(next, cx);
        });

        // Адаптеры драйвера `Motion` — состояние по стабильным ключам витрины;
        // кадр каждый просит только пока его ход идёт (в покое и при reduced — нет).
        let m = Motion::of(cx);
        let value_fraction = m.value(window, cx, "gallery-motion-value", self.fraction, motion::GRAPH, Curve::Out);
        let toggle_fraction = m.toggle(window, cx, "gallery-motion-toggle", self.motion_switch_on, motion::STATE);
        let once_fraction = Curve::Out.at(m.once(window, cx, "gallery-motion-once", Duration::ZERO, motion::ENTER));
        // Цикл спрашивают только здесь: уход со страницы или выключенный
        // переключатель ниже прекращают запросы — и кадры останавливаются.
        let cycle_phase = if self.motion_switch_on { m.cycle(window, cx, motion::SPIN) } else { 0.0 };

        let mut fraction_row = div().flex().flex_row().items_center().flex_wrap().gap(px(sizes::GAP_X));
        for (index, step) in FRACTIONS.iter().enumerate() {
            let selected = (self.fraction - step).abs() < f32::EPSILON;
            let button = if selected {
                Button::primary(palette, FRACTION_IDS[index], FRACTION_NAMES[index])
            } else {
                Button::secondary(palette, FRACTION_IDS[index], FRACTION_NAMES[index])
            }
            .focus(self.focus_fractions[index].clone())
            .on_click(cx, move |this, _w, cx| {
                this.fraction = *step;
                cx.notify();
            });
            fraction_row = fraction_row.child(button);
        }
        let restart_once =
            Button::secondary(palette, "gallery-motion-restart-once", loc(lang, "Сыграть once заново", "Replay once"))
                .focus(self.focus_motion_restart.clone())
                .on_click(cx, |_this, window, cx| {
                    Motion::of(cx).restart_this_once(window, cx, "gallery-motion-once");
                    cx.notify();
                });
        let cycle_dot =
            div().relative().w(px(260.0)).h(px(sizes::PROGRESS_TRACK_H)).rounded_full().bg(col(palette.border)).child(
                div()
                    .absolute()
                    .top(px(0.0))
                    .left(px((cycle_phase * 254.0).round()))
                    .w(px(sizes::PROGRESS_TRACK_H))
                    .h(px(sizes::PROGRESS_TRACK_H))
                    .rounded_full()
                    .bg(col(palette.accent_text)),
            );

        let live = div()
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_Y))
            .child(row(vec![
                Spinner::new(palette, "gallery-motion-spinner", tr(lang, "Работа")).into_any_element(),
                note_text(&palette, tr(lang, "Работа")).into_any_element(),
                Progress::indeterminate(palette, "gallery-motion-ind", tr(lang, "Сборка")).width(260.0).into_any_element(),
                div().w(px(220.0)).child(
                    Switch::new(palette, "gallery-motion-switch", tr(lang, "Переключатель"), self.motion_switch_on)
                        .focus(self.focus_motion_switch.clone())
                        .on_click(cx, |this, _w, cx| {
                            this.motion_switch_on = !this.motion_switch_on;
                            cx.notify();
                        }),
                ).into_any_element(),
            ]))
            .child(row(vec![
                note_text(&palette, loc(lang, "value (GRAPH):", "value (GRAPH):")).into_any_element(),
                motion_bar(&palette, value_fraction).into_any_element(),
                fraction_row.into_any_element(),
                Mono::decorative(palette, format!("{:.0}%", value_fraction * 100.0)).into_any_element(),
            ]))
            .child(row(vec![
                note_text(&palette, loc(lang, "toggle (STATE/LEAVE, цель — переключатель выше):", "toggle (STATE/LEAVE, target — the switch above):"))
                    .into_any_element(),
                motion_bar(&palette, toggle_fraction).into_any_element(),
                Mono::decorative(palette, format!("{:.0}%", toggle_fraction * 100.0)).into_any_element(),
            ]))
            .child(row(vec![
                note_text(&palette, loc(lang, "once (ENTER):", "once (ENTER):")).into_any_element(),
                motion_bar(&palette, once_fraction).into_any_element(),
                restart_once.into_any_element(),
                Mono::decorative(palette, format!("{:.0}%", once_fraction * 100.0)).into_any_element(),
            ]))
            .child(row(vec![
                note_text(&palette, loc(lang, "cycle (SPIN, только на этой странице):", "cycle (SPIN, only on this page):"))
                    .into_any_element(),
                cycle_dot.into_any_element(),
                Mono::decorative(palette, format!("{:.0}%", cycle_phase * 100.0)).into_any_element(),
            ]))
            .child(row(vec![
                Skeleton::new(palette, "gallery-skeleton", tr(lang, "Загрузка"), 120.0, 20.0).into_any_element(),
                LiveDot::new(palette, "gallery-live-dot", loc(lang, "Подключено", "Connected"), Tone::Success).into_any_element(),
                TypingDots::new(palette, "gallery-typing-dots", loc(lang, "Печатает", "Typing")).into_any_element(),
                ResultMark::new(palette, "gallery-result-ok", tr(lang, "Готово"), true, 20.0).into_any_element(),
                ResultMark::new(palette, "gallery-result-fail", tr(lang, "Ошибка"), false, 20.0).into_any_element(),
                note_text(&palette, loc(lang, "Готовые индикаторы движения: скелетон, живая точка, точки печати, знаки результата.", "Ready motion indicators: skeleton, live dot, typing dots, result marks.")).into_any_element(),
            ]))
            .child(row(vec![
                reduced_button.into_any_element(),
                note_text(&palette, loc(lang, "При выключенном движении анимации сразу дают конечное состояние, циклы стоят, смысл виден цветом, значком и текстом.", "With motion off, animations jump to their end state, cycles stop, and meaning stays visible in colour, icon and text.")).into_any_element(),
            ]));

        let mut table = div().flex().flex_col().gap(px(sizes::GAP_Y));
        for step in motion::SCALE {
            table = table.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(sizes::GAP_X))
                    .w_full()
                    .child(div().w(px(110.0)).child(Mono::decorative(palette, step.name)))
                    .child(
                        div()
                            .w(px(64.0))
                            .child(Mono::decorative(palette, format!("{} мс", (step.secs * 1000.0).round() as u32))),
                    )
                    .child(div().w(px(110.0)).child(Mono::decorative(palette, step.curve.name())))
                    .child(div().flex_1().min_w(px(0.0)).child(note_text(&palette, step_what(lang, step)))),
            );
        }
        let mut curves = div().flex().flex_row().flex_wrap().gap(px(sizes::GAP_X));
        for curve in Curve::ALL {
            curves = curves.child(Mono::decorative(palette, curve.name()));
        }

        div()
            .w_full()
            .px(px(sizes::CONTENT_PAD_X))
            .py(px(sizes::CONTENT_PAD_Y))
            .flex()
            .flex_col()
            .gap(px(sizes::GAP_SECTIONS))
            .bg(col(palette.bg))
            .child(section(palette, "gallery-motion-live-label", loc(lang, "Движение вживую", "Motion, live"), vec![live.into_any_element()]))
            .child(section(palette, "gallery-motion-scale-label", loc(lang, "Шкала времени (docs/MOTION.md)", "Time scale (docs/MOTION.md)"), vec![
                table.into_any_element(),
                row(vec![
                    note_text(&palette, loc(lang, "Кривые:", "Curves:")).into_any_element(),
                    curves.into_any_element(),
                ])
                .into_any_element(),
                note_text(&palette, format!("STAGGER {} мс · STAGGER_MAX {}", (motion::STAGGER * 1000.0).round() as u32, motion::STAGGER_MAX)).into_any_element(),
                note_text(&palette, loc(lang, "В покое кадров нет: кадр просится только на время анимации; счётчик кадров — в строке состояния.", "No frames at rest: a frame is requested only while animating; the frame counter is in the status bar.")).into_any_element(),
            ]))
    }
}

// ─── Открытие отдельным окном (библиотечный API) ─────────────────────────────

/// Стартовые настройки витрины при открытии: тема, язык, страница и
/// движение. Это копия вызывающего на момент вызова: витрина держит её
/// только в состоянии своего окна, обратно приложению ничего не пишет
/// (шапка витрины меняет тему/язык/движимость только локально, см. шапку
/// модуля). `Default` — тема системы, язык системы, страница
/// «Компоненты», движение наследуется от приложения в момент открытия.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GallerySettings {
    pub theme: ThemeChoice,
    pub lang: Lang,
    /// Страница при открытии: 0 — «Компоненты», 1 — «Движение».
    pub page: usize,
    /// Запрос движения; `None` — унаследовать `cx.reduce_motion()` приложения.
    pub reduced_motion: Option<bool>,
}

impl Default for GallerySettings {
    fn default() -> Self {
        GallerySettings { theme: ThemeChoice::System, lang: system_language(), page: 0, reduced_motion: None }
    }
}

impl GallerySettings {
    /// Прижать страницу к двум существующим (больше 1 — страница движения).
    pub fn normalized(mut self) -> GallerySettings {
        if self.page > 1 {
            self.page = 1;
        }
        self
    }
}

/// Эффективное значение «меньше движения» при открытии витрины: явный
/// запрос настроек старше текущего значения приложения.
fn resolve_reduced(requested: Option<bool>, current: bool) -> bool {
    requested.unwrap_or(current)
}

thread_local! {
    /// Окно витрины уже запрошено, но задача открытия ещё не дошла до
    /// `on_window_closed` (или результата ошибки): второй вызов в этот
    /// промежуток ошибкой, а не вторым окном.
    static GALLERY_OPENING: Cell<bool> = const { Cell::new(false) };
    /// Значение `reduce_motion` приложения до открытия — вернуть при закрытии.
    static GALLERY_PREV_REDUCED: Cell<Option<bool>> = const { Cell::new(None) };
    /// Подписка `on_window_closed` текущего открытия; заменяется следующим
    /// открытием (из колбэка её не трогаем: снимок по WindowId и так мёртв).
    static GALLERY_CLOSED_SUB: RefCell<Option<gpui::Subscription>> = const { RefCell::new(None) };
}

/// Окно витрины, если оно уже открыто в этом приложении: поиск по типу
/// корня вида среди всех окон, без собственной таблицы ручек.
pub fn gallery_window(cx: &App) -> Option<gpui::WindowHandle<GalleryView>> {
    cx.windows().into_iter().find_map(|handle| handle.downcast::<GalleryView>())
}

/// Закрыть окно витрины, если оно открыто; возвращает, было ли оно.
/// Закрытие идёт обычным путём окна — сработает тот же
/// `on_window_closed`, который восстанавливает движение приложения.
pub fn close_gallery(cx: &mut App) -> bool {
    match gallery_window(cx) {
        Some(handle) => handle.update(cx, |_view, window, _cx| window.remove_window()).is_ok(),
        None => false,
    }
}

/// Открыть витрину отдельным окном в уже запущенном приложении: event
/// loop не трогается, окно — [`GalleryView`] 1440×900 (минимум 1040×640)
/// с заголовком на языке настроек. Если окно уже открыто — новое не
/// создаётся: существующее активируется, а задачей возвращается готовый
/// `Ok(handle)`; если окно ещё только создаётся — готовая ошибка.
///
/// Тема и язык: значения копируются из `settings` в состояние окна;
/// переключения на самой витрине правят только это окно (свои поля и свой
/// заголовок). Движение: до создания окна сохраняется прежнее
/// `cx.reduce_motion()` приложения и ставится эффективное из настроек;
/// при закрытии окна (`on_window_closed` по его id) прежнее значение
/// восстанавливается — приложение после витрины видит своё движение.
///
/// Возвращает задачу открытия, как `anvil_gpui::open_kit_window`:
/// вызывающий решает, глушить ли ошибку журналом
/// (`detach_and_log_err`); отброшенная задача отменяет запрос окна.
pub fn open_gallery(
    cx: &mut App,
    settings: GallerySettings,
) -> gpui::Task<gpui::Result<gpui::WindowHandle<GalleryView>>> {
    let settings = settings.normalized();
    if let Some(handle) = gallery_window(cx) {
        let _ = handle.update(cx, |_view, window, _cx| window.activate_window());
        cx.activate(true);
        return gpui::Task::ready(Ok(handle));
    }
    if GALLERY_OPENING.with(|flag| flag.replace(true)) {
        return gpui::Task::ready(Err(std::io::Error::other("gallery window is already opening").into()));
    }
    let previous_reduced = cx.reduce_motion();
    let effective_reduced = resolve_reduced(settings.reduced_motion, previous_reduced);
    GALLERY_PREV_REDUCED.with(|slot| slot.set(Some(previous_reduced)));
    if effective_reduced != previous_reduced {
        cx.set_reduce_motion(effective_reduced);
    }
    let bounds = gpui::Bounds::centered(None, gpui::size(px(sizes::WINDOW_W), px(sizes::WINDOW_H)), cx);
    let opening = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                title: Some(loc(settings.lang, "anvil-gpui — витрина", "anvil-gpui — gallery").into()),
                appears_transparent: false,
                traffic_light_position: None,
            }),
            window_min_size: Some(gpui::size(px(sizes::WINDOW_MIN_W), px(sizes::WINDOW_MIN_H))),
            ..Default::default()
        },
        move |_window, cx| {
            let weak_slot: WeakSlot = Rc::new(RefCell::new(None));
            let counters = Rc::new(RefCell::new(CountState::default()));
            let entity = cx.new(|cx| {
                GalleryView::with(
                    cx,
                    settings.theme,
                    settings.lang,
                    settings.page,
                    settings.reduced_motion,
                    Rc::clone(&weak_slot),
                    Rc::clone(&counters),
                )
            });
            *weak_slot.borrow_mut() = Some(entity.downgrade());
            entity
        },
    );
    cx.activate(true);
    cx.spawn(async move |cx| {
        let result = opening.await;
        match &result {
            Ok(handle) => {
                let window_id = handle.window_id();
                cx.update(|cx| {
                    let subscription = cx.on_window_closed(move |cx, closed_id| {
                        if closed_id == window_id {
                            if let Some(previous) = GALLERY_PREV_REDUCED.with(|slot| slot.take()) {
                                cx.set_reduce_motion(previous);
                            }
                            GALLERY_OPENING.with(|flag| flag.set(false));
                        }
                    });
                    GALLERY_CLOSED_SUB.with(|slot| *slot.borrow_mut() = Some(subscription));
                });
            }
            Err(_) => {
                GALLERY_OPENING.with(|flag| flag.set(false));
                GALLERY_PREV_REDUCED.with(|slot| slot.set(None));
                if effective_reduced != previous_reduced {
                    cx.update(|cx| cx.set_reduce_motion(previous_reduced));
                }
            }
        }
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use anvil_gpui::running_chip_name;
    use std::collections::HashSet;

    /// Все пары (имя, подпись) действий страницы компонентов, где одно слово
    /// показывают несколько сцен. Уникальность проверяет и настоящий дамп
    /// дерева (`tools/check_a11y_tree.py`, задача 4.3) — этот тест ловит
    /// регрессию таблиц без окна.
    fn scene_pairs(lang: Lang) -> Vec<(&'static str, &'static str)> {
        let mut pairs = vec![
            page_tab_pair(lang, 0),
            page_tab_pair(lang, 1),
            side_page_pair(lang, 0),
            side_page_pair(lang, 1),
            pages_overview_pair(lang),
        ];
        for index in 0..3 {
            pairs.push(segmented_pair(lang, index));
            pairs.push(nav_tab_pair(lang, index));
            pairs.push(nav_item_pair(lang, index));
        }
        for index in 0..2 {
            pairs.push(panel_item_pair(lang, index));
        }
        pairs
    }

    #[test]
    fn action_names_are_distinct_per_language_and_start_with_visible_word() {
        for lang in [Lang::Ru, Lang::En] {
            let pairs = scene_pairs(lang);
            let names: HashSet<&str> = pairs.iter().map(|(aria, _visible)| *aria).collect();
            assert_eq!(names.len(), pairs.len(), "дубли имён действий {lang:?}: {pairs:?}");
            for (aria, visible) in &pairs {
                assert!(!aria.is_empty() && !visible.is_empty(), "{lang:?}: пустое имя или подпись");
                assert!(aria.starts_with(visible), "{lang:?}: имя {aria:?} не начинается с подписи {visible:?}");
            }
        }
    }

    /// Новые сцены (4.1): имена чипов запущенного и кнопок поля сочетания
    /// различны в обоих языках, цепочка называет все четыре узла словами,
    /// а `running_chip_name` не оставляет хвостового пробела без хвоста.
    #[test]
    fn chip_and_hotkey_scene_names_are_distinct_and_chain_names_every_node() {
        assert_eq!(running_chip_name("Lantern", "2:14"), "Lantern 2:14");
        assert_eq!(running_chip_name("Lantern", ""), "Lantern");
        for lang in [Lang::Ru, Lang::En] {
            let names = [
                running_chip_a11y_name(lang, true),
                running_chip_a11y_name(lang, false),
                hotkey_button_name(lang, true),
                hotkey_button_name(lang, false),
            ];
            let unique: HashSet<&str> = names.iter().copied().collect();
            assert_eq!(unique.len(), names.len(), "дубли имён новых сцен {lang:?}: {names:?}");
            assert!(names.iter().all(|name| !name.is_empty()), "{lang:?}: пустое имя сцены");
            let chain = chain_name(lang);
            for node in chain_nodes() {
                assert!(chain.contains(node.name(lang)), "{lang:?}: цепочка {chain:?} без узла {node:?}");
            }
        }
    }

    /// Открытие окна (4.4): явный запрос движения старше приложения,
    /// без запроса наследуется текущее — прежнее значение при закрытии
    /// восстанавливается именно оно.
    #[test]
    fn resolve_reduced_prefers_the_request_over_the_callers_value() {
        assert!(resolve_reduced(Some(true), false));
        assert!(!resolve_reduced(Some(false), true));
        assert!(resolve_reduced(None, true));
        assert!(!resolve_reduced(None, false));
    }

    /// Настройки витрины — копия вызывающего: страница прижимается к двум
    /// существующим, а правка одной копии не трогает другую и дефолт.
    #[test]
    fn gallery_settings_normalize_page_and_are_independent_copies() {
        let base = GallerySettings::default();
        assert_eq!(base.page, 0);
        assert_eq!(base.reduced_motion, None);
        let mut moved = base;
        moved.page = 99;
        moved.theme = ThemeChoice::Dark;
        moved.lang = Lang::En;
        let normalized = moved.normalized();
        assert_eq!(normalized.page, 1);
        assert_eq!(normalized.theme, ThemeChoice::Dark);
        assert_eq!(normalized.lang, Lang::En);
        assert_eq!(base.page, 0, "исходная копия не изменилась");
        assert_eq!(base.theme, ThemeChoice::System);
    }

    #[test]
    fn three_settings_buttons_have_three_names() {
        for lang in [Lang::Ru, Lang::En] {
            let names = [icon_button_name(lang, 6), open_settings_name(lang), gear_menu_name(lang)];
            let unique: HashSet<&&str> = names.iter().collect();
            assert_eq!(unique.len(), 3, "{lang:?}: {names:?}");
            // Видимая подсказка шестерёнки при этом остаётся короткой.
            assert_eq!(button_name(lang, 6), loc(lang, "Настройки", "Settings"));
        }
    }
}
