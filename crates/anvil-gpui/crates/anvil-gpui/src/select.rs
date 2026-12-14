//! Выпадающий выбор одного из многих (`select` в `anvil-ui`): поле 30 с
//! текущим значением и галочкой вниз, по щелчку — список поднятым слоем под
//! полем (внизу нет места — над ним, решает `anchored` в [`crate::menu`]),
//! левым краем по полю, не уже поля и не уже самой длинной подписи, не выше
//! [`SELECT_ROWS`] строк — дальше прокрутка; текущий вариант — галочкой.
//! В фокусе закрытого поля ↑/↓ меняют значение без списка, Enter и пробел
//! открывают список. Длинное значение — многоточием, целиком в подсказке.
//! Это не отдельный попап: список — тот же [`Menu`], что у действий и у
//! будущей `split_button` (фон `popup`, рамка `border_strong`, тень, закрытие
//! по Esc и щелчку мимо, возврат фокуса триггеру), с выравниванием
//! [`MenuAlign::Start`] и пунктами выбора [`MenuItem::check`].
//!
//! Числа и цвета — те же, что у `select` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md` §7: поле высотой 30
//! ([`sizes::CONTROL_H`]), скругление 6 ([`sizes::RADIUS_CONTROL`]), текст от
//! левого края +12, галочка 16 у правого края (центр — правый край минус 18),
//! фон `raised` с рамкой `border`; под курсором и открытое — `hover` и
//! `border_strong`; недоступное — плоское, текст `faint`. Подпись — 14
//! обычным ([`BODY`]). Движение списка — внутри [`Menu`]: появление ступень
//! [`crate::motion::STATE`], уход — [`crate::motion::LEAVE`] в фазе закрытия
//! ([`MenuState::begin_close`](crate::menu::MenuState::begin_close) →
//! [`.closing(true)`](Select::closing)): панель ещё рисуется прозрачнеющей,
//! но обработчиков, фокуса и курсора у неё уже нет. Каждое открытие и каждое
//! закрытие — своё поколение ([`.generation(..)`](Select::generation)), id
//! анимаций между показами не повторяются. При «меньше движения» панель
//! сразу в конечном состоянии, а уход вызывающий завершает мгновенно
//! (схема таймера — ниже); смысл не теряется.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): палитра, `id` поля,
//! `id` панели меню и имя для диктора — обязательные аргументы конструктора
//! (имя — локализуемое, вызывающий передаёт `tr(lang, …)`, как у
//! [`crate::menu::Menu::new`]); имя и отключённость каждого варианта —
//! обязательные аргументы [`SelectOption::new`]. Поле — роль `ComboBox` с
//! именем, значением (`aria_value` — подпись текущего варианта) и
//! `aria_expanded`; пункты — `MenuItemCheckBox` с `aria_toggled` у
//! [`Menu`]. Отключённый вариант остаётся в дереве с ролью и именем, но без
//! фокуса, обработчиков и курсора-руки; недоступное поле не попадает в цикл
//! Tab вовсе. Ручка поля — остановку Tab (`tab_stop_handle` из состояния
//! вида), ручки пунктов — обычные `cx.focus_handle()` без остановки:
//! Tab внутри открытого списка закрывает его и возвращает фокус полю
//! (работа [`Menu`]), остановка в окне одна — на поле.
//!
//! Клавиатура:
//! - закрытое поле в фокусе: ↓ — следующий, ↑ — предыдущий доступный вариант
//!   (без списка, как `select` в `anvil-ui`: у краёв — остаться, не по кругу;
//!   отключённые пропускаются), значение меняется сразу; Enter/Space —
//!   клик GPUI одним путём с мышью и Invoke ([`.on_toggle`]);
//! - открытый список: стрелки/Home/End двигают фокус по пунктам и не
//!   выбирают, Enter/Space и Invoke выбирают сфокусированный, Escape и Tab
//!   закрывают с возвратом фокуса полю — всё это [`Menu`], а прокручиваемая
//!   колонка следует за фокусом ручкой
//!   [`MenuState::scroll_handle`](crate::menu::MenuState::scroll_handle)
//!   (передаётся в [`.scroll_handle(..)`](Select::scroll_handle), та же —
//!   в [`focus_open_item`]): сфокусированный пункт всегда виден, за краем
//!   длинного списка курсор не теряется; если фокус остался на поле (список
//!   открыли, но фокус в него не перевели), ↑/↓ ставят фокус на текущий
//!   вариант, Escape закрывает.
//!
//! Подключение (делает интегратор, не этот модуль). Состояние списка —
//! [`MenuState`](crate::menu::MenuState) в виде программы; Select только
//! рисует поле и панель и пробрасывает его поля в [`Menu`]:
//!
//! ```text
//! // в lib.rs набора:
//! pub mod select;
//! pub use select::{Select, SelectOption, focus_open_item};
//!
//! // состояние вида: MenuState списка, ручка поля (bind_trigger_focus той же
//! // самой ручкой), ручки на каждый вариант + ручка панели
//! // (cx.focus_handle(), не tab_stop):
//! //   select_state: MenuState = MenuState::new()
//! //   select_focus: FocusHandle = tab_stop_handle(cx)
//! //   select_items / select_panel — focus_handle() на вариант и на панель
//! //   select_value: T, select_options: Vec<SelectOption<T>>
//! // отрисовка (корень — относительный на всё окно; корень Select занимает
//! // ровно поле, поэтому capture на обёртке даёт границе поля; scrim —
//! // пока список открыт, в уходе его уже нет; панель — пока виден):
//! div().relative().size_full()
//!     .when(self.select_state.is_open(), |root| root
//!         .child(MenuScrim::new("theme-select-scrim")
//!             .on_dismiss(cx, |this, window, cx| this.dismiss_select(window, cx))))
//!     .child(div().on_children_prepainted(self.select_state.capture()).child(
//!         Select::new(palette, "theme-select", "theme-select-list",
//!             tr(lang, "Тема"), options, self.theme, 220.0)
//!             .focus(self.select_focus.clone())
//!             .item_focus_handles(self.select_items.clone())
//!             .container_focus(self.select_panel.clone())
//!             .open(self.select_state.is_open())
//!             .closing(self.select_state.is_closing())
//!             .generation(self.select_state.generation())
//!             .scroll_handle(self.select_state.scroll_handle())
//!             .anchor_bounds(self.select_state.anchor())
//!             // переключение полем: открыть (в т.ч. посреди ухода —
//!             // toggle ставит новое поколение и сбрасывает уход) и
//!             // поставить фокус с прокруткой на текущий вариант;
//!             // закрыть — уходом, а не мгновенно
//!             .on_toggle(cx, |this, window, cx| this.toggle_select(window, cx))
//!             // выбор: значение, уход, фокус полю
//!             .on_change(cx, |this, value, window, cx| {
//!                 this.theme = value;
//!                 this.select_state.begin_close();
//!                 this.select_state.return_focus(window, cx);
//!                 this.schedule_select_finish(cx);
//!                 cx.notify();
//!             })
//!             // Escape/Tab из списка: фокус полю Menu уже вернул
//!             .on_close(cx, |this, _window, cx| {
//!                 this.select_state.begin_close();
//!                 this.schedule_select_finish(cx);
//!                 cx.notify();
//!             }),
//!     ))
//! ```
//!
//! Таймер конца ухода владеет вызывающий: [`MenuState::begin_close`]
//! только начинает фазу, завершает её `finish_close` — по таймеру
//! [`crate::motion::LEAVE`] или сразу при «меньше движения». Точная схема
//! (та же, что в примере `menus.rs` у `anvil-gpui`):
//!
//! ```text
//! fn schedule_select_finish(&mut self, cx: &mut Context<Self>) {
//!     if Motion::reduced(cx) {           // меньше движения — сразу
//!         self.select_state.finish_close();
//!         return;
//!     }
//!     let generation = self.select_state.generation();
//!     let delay = motion::duration(motion::LEAVE);
//!     cx.spawn(|this, cx| async move {
//!         cx.background_executor().timer(delay).await;
//!         let _ = this.update(cx, |this, cx| {
//!             // Поколение уехало (быстрое повторное открытие или второй
//!             // уход) — таймер протух, новый показ не трогаем.
//!             if this.select_state.generation() == generation {
//!                 this.select_state.finish_close();
//!             }
//!             cx.notify();
//!         });
//!     }).detach();
//! }
//! // начало ухода — везде вместо мгновенного close():
//! //   select_state.begin_close(); schedule_select_finish(cx);
//! // toggle посреди ухода: select_state.toggle() (set_open(true) внутри —
//! // новое поколение, closing сброшен, фокус и прокрутка — как при обычном
//! // открытии); протухший таймер ухода сработает вхолостую по guard выше.
//! // повторный begin_close в уходе — без эффекта и без нового поколения:
//! // первый таймер по-прежнему завершает этот уход.
//! //
//! // fn toggle_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
//! //     if self.select_state.is_open() {
//! //         self.select_state.begin_close();
//! //         self.schedule_select_finish(cx);
//! //     } else {
//! //         self.select_state.set_open(true);
//! //         focus_open_item(&self.select_options, &self.theme, &self.select_items,
//! //             Some(&self.select_state.scroll_handle()), window, cx);
//! //     }
//! //     cx.notify();
//! // }
//! // fn dismiss_select(&mut self, window: &mut Window, cx: &mut Context<Self>) {
//! //     self.select_state.begin_close();
//! //     self.select_state.return_focus(window, cx);
//! //     self.schedule_select_finish(cx);
//! //     cx.notify();
//! // }
//! ```
//!
//! Панель внутри строится из шаблона [`Menu`]: обработчики активации и
//! закрытия ставятся в билдерах ([`.on_change`]/[.on_close]) — там есть
//! `Context<V>` вызывающего, которого у `RenderOnce` нет; отрисовка только
//! добавляет открытие/уход, поколение, границы, ширину, ручку прокрутки,
//! фокусы и лимит строк к готовому шаблону. Шаблон не нужен вызывающему:
//! без `on_change`/`on_close` список рисуется обычным [`Menu`] без
//! активации, как у самого меню.
//!
//! Границы: значение вне вариантов — поле пусто, `aria_value` нет, в списке
//! галочки нет, фокус при открытии уходит на первый доступный вариант (и
//! прокручивается к нему); пустой список вариантов — поле только
//! показывает (открывать нечего); уход без вызванного `finish_close`
//! панель не убирает — это контракт таймера выше, не компонента.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnyView, App, Bounds, Context, FocusHandle, KeyDownEvent, Pixels, Rgba, Role, ScrollHandle,
    SharedString, TextRun, Window, div, px,
};

use crate::icons::Icon;
use crate::menu::{CloseCore, Menu, MenuAlign, MenuEntry, MenuItem, menu_width};
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, Role as TextRole};

/// Сколько вариантов видно без прокрутки (`SELECT_ROWS` в `anvil-ui`).
pub const SELECT_ROWS: usize = 10;

/// Отступ текста поля от левого края, px (`rect.left() + 12` в `select`).
const PAD_X: f32 = 12.0;
/// Зазор между подписью и галочкой поля, px (`chevron.left() - 6` дальше).
const CHEVRON_GAP: f32 = 6.0;
/// Правый отступ галочки поля, px: центр галочки — правый край минус 18,
/// размер 16, значит отступ справа 18 − 8.
const CHEVRON_MARGIN_R: f32 = 10.0;
/// Размер галочки поля, px ([`sizes::ICON_IN_CONTROL`]).
const CHEVRON_SIZE: f32 = sizes::ICON_IN_CONTROL;

/// Цвет GPUI из канала палитры (как `col` у кнопок и меню).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Единое ядро переключения/закрытия без значения: обработчик вида через
/// слабую ссылку (`docs/GPUI-KIT.md` §3.2) — вид в ядро напрямую не попадает.
type ToggleCore = Rc<dyn Fn(&mut Window, &mut App)>;

/// Единое ядро смены значения по индексу: закрытые ↑/↓ зовут его напрямую;
/// список зовёт то же ядро через шаблон [`Menu`] (см. шапку модуля).
type ChangeCore = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Один вариант выбора. Имя для диктора — обязательный аргумент
/// конструктора; подпись на экране по умолчанию совпадает с именем, но
/// задаётся отдельно (`.label(...)`) и никогда в имя не выводится. Имена —
/// локализуемые: вызывающий передаёт `tr(lang, …)` или владеющую строку.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectOption<T> {
    value: T,
    label: SharedString,
    name: SharedString,
    disabled: bool,
}

impl<T> SelectOption<T> {
    /// Вариант со значением `value` и именем `name` для диктора.
    pub fn new(value: T, name: impl Into<SharedString>) -> SelectOption<T> {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "вариант select без имени для диктора");
        SelectOption { value, label: name.clone(), name, disabled: false }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> SelectOption<T> {
        self.label = label.into();
        self
    }

    /// Отключённый вариант: виден (`faint`), но не фокусируется, стрелки его
    /// пропускают, обработчики не вешаются; узел с ролью и именем в дереве
    /// остаётся. Причину вызывающий пишет в подпись, как у пунктов меню.
    pub fn disabled(mut self, disabled: bool) -> SelectOption<T> {
        self.disabled = disabled;
        self
    }

    /// Значение варианта.
    pub fn value(&self) -> &T {
        &self.value
    }

    /// Имя для диктора.
    pub fn name(&self) -> &SharedString {
        &self.name
    }

    /// Подпись на экране.
    pub fn label_text(&self) -> &SharedString {
        &self.label
    }

    /// Доступен ли вариант сейчас (не отключён вызывающим).
    pub fn is_enabled(&self) -> bool {
        !self.disabled
    }
}

/// Индекс выбранного значения среди вариантов или `None`, если его там нет.
fn selected_index<T: PartialEq>(options: &[SelectOption<T>], selected: &T) -> Option<usize> {
    options.iter().position(|option| &option.value == selected)
}

/// Флаги отключённости по вариантам — вход чистой логики стрелок.
fn disabled_flags<T>(options: &[SelectOption<T>]) -> Vec<bool> {
    options.iter().map(|option| option.disabled).collect()
}

/// Куда ведёт ↓/↑ закрытого поля: следующий/предыдущий доступный вариант.
/// Как `select` в `anvil-ui` — с зажимом у краёв, не по кругу: у края
/// доступного дальше нет — `None` (значение не меняется, события нет).
/// Текущего нет — вперёд первый доступный, назад последний. Доступных нет
/// вовсе — `None`.
fn closed_step(flags: &[bool], current: Option<usize>, forward: bool) -> Option<usize> {
    let Some(current) = current.filter(|index| *index < flags.len()) else {
        return if forward {
            flags.iter().position(|disabled| !disabled)
        } else {
            flags.iter().rposition(|disabled| !disabled)
        };
    };
    if forward {
        ((current + 1)..flags.len()).find(|index| !flags[*index])
    } else {
        (0..current).rev().find(|index| !flags[*index])
    }
}

/// Куда поставить фокус при открытии списка: текущий вариант, если он
/// доступен; иначе первый доступный. `None` — доступных нет.
fn open_focus_index(flags: &[bool], current: Option<usize>) -> Option<usize> {
    if let Some(current) = current.filter(|index| *index < flags.len() && !flags[*index]) {
        return Some(current);
    }
    flags.iter().position(|disabled| !disabled)
}

/// Записи списка для [`Menu`]: каждый вариант — пункт выбора с галочкой у
/// текущего (`menu_check` в `anvil-ui`); отключённость пробрасывается в
/// [`MenuItem::disabled`], имена и подписи — как задал вызывающий.
fn entries_from<T>(options: &[SelectOption<T>], selected: Option<usize>) -> Vec<MenuEntry> {
    options
        .iter()
        .enumerate()
        .map(|(index, option)| {
            MenuEntry::item(
                MenuItem::check(option.name.clone(), selected == Some(index))
                    .label(option.label.clone())
                    .disabled(option.disabled),
            )
        })
        .collect()
}

/// Цвета поля в состоянии. Открытое — те же, что под курсором (`hover` /
/// `border_strong`), как в `select` у `anvil-ui`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FieldStyle {
    fill: Rgba,
    border: Rgba,
    fg: Rgba,
    chevron_fg: Rgba,
}

fn field_style(palette: &Palette, enabled: bool, open: bool) -> FieldStyle {
    if !enabled {
        return FieldStyle {
            fill: palette.raised,
            border: palette.border,
            fg: palette.faint,
            chevron_fg: palette.faint,
        };
    }
    if open {
        return FieldStyle {
            fill: palette.hover,
            border: palette.border_strong,
            fg: palette.text,
            chevron_fg: palette.weak,
        };
    }
    FieldStyle { fill: palette.raised, border: palette.border, fg: palette.text, chevron_fg: palette.weak }
}

/// Место подпись в поле, px: ширина минус текст слева 12, зазор 6, галочка
/// 16 и её правый отступ 10 (`room` в `anvil-ui`, не уже 10). Длиннее —
// подпись обрежется многоточием, а полная уйдёт в подсказку.
fn label_room(width: f32) -> f32 {
    (width - PAD_X - CHEVRON_GAP - CHEVRON_SIZE - CHEVRON_MARGIN_R).max(10.0)
}

/// Обрежется ли подпись многоточием при такой замеренной ширине и месте.
fn label_is_cut(measured: f32, room: f32) -> bool {
    measured > room
}

/// Замеренная ширина текста ролью `role` (тот же приём, что в [`crate::menu`]).
fn text_width(window: &Window, text: &SharedString, role: TextRole) -> f32 {
    let run = TextRun { len: text.len(), font: role.font(), ..Default::default() };
    let line = window.text_system().shape_line(text.clone(), role.size_px(), &[run], None);
    f32::from(line.width)
}

/// Индекс записи среди прямых детей прокручиваемой колонки меню: запись
/// `i` стоит после `i` разделителей-зазоров, то есть ребёнок `2 × i`. Этим
/// индексом `ScrollHandle::scroll_to_item` прокручивает колонку к пункту
/// (та же формула, что `child_index` в [`crate::menu`]).
fn child_index(entry: usize) -> usize {
    entry * 2
}

/// Поставить фокус на текущий вариант при открытии списка (доступен — он,
/// иначе первый доступный; см. [`open_focus_index`]) и прокрутить список к
/// нему ручкой `scroll`
/// ([`MenuState::scroll_handle`](crate::menu::MenuState::scroll_handle) —
/// той же, что передана в [`.scroll_handle(..)`](Select::scroll_handle);
/// текущий вариант за десятой строкой иначе остался бы невидимым).
/// Вызывающий зовёт это из обработчика переключения после открытия — без
/// этого фокус остался бы на поле, и стрелки/Escape списка не услышит
/// (мышь при этом работает: клик по пункту фокусирует его сам GPUI).
/// Возвращает, удалось ли.
pub fn focus_open_item<T: PartialEq>(
    options: &[SelectOption<T>],
    selected: &T,
    handles: &[FocusHandle],
    scroll: Option<&ScrollHandle>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let flags = disabled_flags(options);
    let Some(index) = open_focus_index(&flags, selected_index(options, selected)) else { return false };
    match handles.get(index) {
        Some(handle) => {
            if let Some(scroll) = scroll {
                scroll.scroll_to_item(child_index(index));
            }
            handle.focus(window, cx);
            true
        }
        None => false,
    }
}

/// Подсказка длинного значения: всплывающий слой, палитру несёт с собой —
/// как подсказка кнопки-значка в [`crate::buttons`].
struct HintView {
    text: SharedString,
    palette: Palette,
}

impl Render for HintView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(col(self.palette.popup))
            .shadow(vec![self.palette.popup_shadow()])
            .border_1()
            .border_color(col(self.palette.border_strong))
            .rounded(px(sizes::RADIUS_CARD))
            .px(px(sizes::GAP_X))
            .py(px(sizes::GAP_Y))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .text_color(col(self.palette.text))
            .child(self.text.clone())
    }
}

/// Выпадающий выбор: поле с текущим значением, список на [`SELECT_ROWS`]
/// видимых строк поверх [`Menu`]. Состояние набора не хранит: выбрано ли
/// значение и открыт ли список — решает вызывающий (`docs/GPUI-KIT.md`
/// §3.3), компонент только рисует и сообщает. Палитра — обязательный
/// аргумент конструктора, как у [`crate::buttons::Button`].
#[derive(gpui::IntoElement)]
pub struct Select<T: PartialEq + Copy + 'static> {
    palette: Palette,
    id: &'static str,
    menu_id: &'static str,
    name: SharedString,
    options: Vec<SelectOption<T>>,
    values: Vec<T>,
    selected: T,
    width: f32,
    disabled: bool,
    open: bool,
    closing: bool,
    generation: usize,
    scroll: Option<ScrollHandle>,
    anchor: Option<Bounds<Pixels>>,
    focus: Option<FocusHandle>,
    item_handles: Vec<FocusHandle>,
    container_focus: Option<FocusHandle>,
    toggle: Option<ToggleCore>,
    change: Option<ChangeCore>,
    close: Option<CloseCore>,
    menu_template: Option<Menu>,
}

impl<T> Select<T>
where
    T: PartialEq + Copy + 'static,
{
    /// Поле с именем `name` для диктора, обязательными палитрой, `id` поля и
    /// `id` панели списка и заданной шириной поля, px (`select(ui, …, ширина)`
    /// в `anvil-ui`). Список не уже поля и не уже самой длинной подписи.
    pub fn new(
        palette: Palette,
        id: &'static str,
        menu_id: &'static str,
        name: impl Into<SharedString>,
        options: Vec<SelectOption<T>>,
        selected: T,
        width: f32,
    ) -> Select<T> {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "select без имени для диктора: {id}");
        debug_assert!(width > 0.0, "select {id} без ширины поля");
        let values = options.iter().map(|option| option.value).collect();
        Select {
            palette,
            id,
            menu_id,
            name,
            options,
            values,
            selected,
            width: width.max(0.0),
            disabled: false,
            open: false,
            closing: false,
            generation: 0,
            scroll: None,
            anchor: None,
            focus: None,
            item_handles: Vec::new(),
            container_focus: None,
            toggle: None,
            change: None,
            close: None,
            menu_template: None,
        }
    }

    /// Индекс текущего значения среди вариантов.
    fn selected_index(&self) -> Option<usize> {
        selected_index(&self.options, &self.selected)
    }

    /// Забрать шаблон списка или построить новый из текущих вариантов —
    /// в него билдеры ставят обработчики активации/закрытия.
    fn take_menu(&mut self) -> Menu {
        self.menu_template.take().unwrap_or_else(|| {
            Menu::new(self.palette, self.menu_id, self.name.clone(), entries_from(&self.options, self.selected_index()))
        })
    }

    /// Отключённое поле целиком: плоское и тихое (`faint`), без фокуса и
    /// остановки Tab, без курсора-руки, обработчиков и списка; узел с ролью,
    /// именем и значением в дереве остаётся, `aria_expanded` — false.
    pub fn disabled(mut self, disabled: bool) -> Select<T> {
        self.disabled = disabled;
        self
    }

    /// Открыт ли список: закрытый и не уходящий [`Menu`] не рисуется вовсе
    /// (подписи не мерятся на каждый кадр закрытого списка). Открывает и
    /// закрывает состояние вызывающего ([`crate::menu::MenuState`]).
    pub fn open(mut self, open: bool) -> Select<T> {
        self.open = open;
        self
    }

    /// Идёт ли уход списка ([`MenuState::is_closing`](crate::menu::MenuState::is_closing)):
    /// панель ещё рисуется прозрачнеющей за [`crate::motion::LEAVE`], но уже
    /// без фокуса, курсора и обработчиков — события в уходе не захватываются.
    /// Завершает уход вызывающий (`finish_close` по таймеру, см. шапку модуля).
    pub fn closing(mut self, closing: bool) -> Select<T> {
        self.closing = closing;
        self
    }

    /// Поколение показа из
    /// [`MenuState::generation`](crate::menu::MenuState::generation): ключ
    /// анимаций появления и ухода, каждое открытие стартует заново и не
    /// наследует конечную прозрачность прошлого показа.
    pub fn generation(mut self, generation: usize) -> Select<T> {
        self.generation = generation;
        self
    }

    /// Ручка прокрутки длинного списка из
    /// [`MenuState::scroll_handle`](crate::menu::MenuState::scroll_handle) —
    /// одна на все кадры: стрелки прокручивают колонку к сфокусированному
    /// варианту, а [`focus_open_item`] — к текущему при открытии. Без неё
    /// прокрутка стрелками не работает (ручка на кадр сбрасывала бы смещение).
    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Select<T> {
        self.scroll = Some(handle);
        self
    }

    /// Границы поля в координатах окна — из
    /// [`MenuState::anchor`](crate::menu::MenuState::anchor). Без них
    /// открытый список в этом кадре пусто (см. шапку модуля про capture).
    pub fn anchor_bounds(mut self, bounds: Option<Bounds<Pixels>>) -> Select<T> {
        self.anchor = bounds;
        self
    }

    /// Ручка фокуса поля с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]). Та же ручка уходит триггером в
    /// [`Menu`]: Escape/Tab из списка возвращают на неё фокус. Необязательна
    /// только у отключённого поля, которое в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> Select<T> {
        self.focus = Some(focus);
        self
    }

    /// Ручка фокуса на каждый вариант, по числу вариантов (обычная
    /// `cx.focus_handle()`, не через `tab_stop_handle`): остановка Tab у
    /// списка одна — на поле. У отключённого варианта ручка не используется.
    pub fn item_focus_handles(mut self, handles: Vec<FocusHandle>) -> Select<T> {
        self.item_handles = handles;
        self
    }

    /// Ручка фокуса самой панели (не остановка Tab) — как у
    /// [`Menu::container_focus`](Menu::container_focus).
    pub fn container_focus(mut self, focus: FocusHandle) -> Select<T> {
        self.container_focus = Some(focus);
        self
    }

    /// Переключение списка щелчком по полю, Enter/Space на сфокусированном
    /// поле (синтезированный клик GPUI) и Invoke — одно ядро, ровно один
    /// вызов на нажатие. Контракт обработчика: переключить состояние
    /// списка и, открывая, перевести фокус с прокруткой на текущий вариант
    /// ([`focus_open_item`]); закрывая — начать уход и поставить таймер
    /// (схема — в шапке модуля). Щелчок по полю посреди ухода снова зовёт
    /// этот обработчик: `toggle()` переоткрывает с новым поколением.
    pub fn on_toggle<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Select<T>
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let view = cx.entity().downgrade();
        self.toggle = Some(Rc::new(move |window, cx| {
            let handler = Rc::clone(&handler);
            let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, window, cx));
        }));
        self
    }

    /// Смена значения: зовётся ровно один раз на выбор — из списка (мышь,
    /// Enter/Space, Invoke у пункта), стрелками закрытого поля и повторно
    /// текущий или отключённый вариант не зовут. Контракт: поставить новое
    /// значение, начать уход списка
    /// ([`MenuState::begin_close`](crate::menu::MenuState::begin_close) —
    /// у закрытого поля это no-op), вернуть фокус полю
    /// ([`MenuState::return_focus`](crate::menu::MenuState::return_focus))
    /// и поставить таймер конца ухода решает обработчик (схема — в шапке
    /// модуля). Мгновенный `close_and_return_focus` состояния здесь не
    /// нужен: он пропускает уход.
    pub fn on_change<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, T, &mut Window, &mut Context<V>) + 'static,
    ) -> Select<T>
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let view = cx.entity().downgrade();
        let field_handler = Rc::clone(&handler);
        let values = self.values.clone();
        self.change = Some(Rc::new(move |index, window, cx| {
            let Some(value) = values.get(index).copied() else { return };
            let handler = Rc::clone(&field_handler);
            let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, value, window, cx));
        }));
        let menu_handler = Rc::clone(&handler);
        let menu_values = self.values.clone();
        let menu = self.take_menu();
        self.menu_template = Some(menu.on_activate(cx, move |view, index, window, cx| {
            let Some(value) = menu_values.get(index).copied() else { return };
            menu_handler.borrow_mut()(view, value, window, cx);
        }));
        self
    }

    /// Закрытие по Escape/Tab изнутри списка и по Escape на поле при
    /// открытом списке. Фокус полю возвращает [`Menu`] до вызова (на поле
    /// он и так уже здесь); обработчик начинает уход
    /// ([`MenuState::begin_close`](crate::menu::MenuState::begin_close)) и
    /// ставит таймер его конца (схема — в шапке модуля).
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Select<T>
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let view = cx.entity().downgrade();
        let field_handler = Rc::clone(&handler);
        self.close = Some(Rc::new(move |window, cx| {
            let handler = Rc::clone(&field_handler);
            let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, window, cx));
        }));
        let menu_handler = Rc::clone(&handler);
        let menu = self.take_menu();
        self.menu_template = Some(menu.on_close(cx, move |view, window, cx| {
            menu_handler.borrow_mut()(view, window, cx);
        }));
        self
    }
}

impl<T> RenderOnce for Select<T>
where
    T: PartialEq + Copy + 'static,
{
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let enabled = !self.disabled;
        debug_assert!(
            self.disabled || self.focus.is_some(),
            "select {} без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))",
            self.id
        );
        debug_assert!(!self.name.is_empty(), "select без имени для диктора");

        let selected = self.selected_index();
        let shown: SharedString = selected
            .and_then(|index| self.options.get(index))
            .map_or_else(|| SharedString::from(""), |option| option.label.clone());
        let open = self.open && enabled && !self.options.is_empty();
        // Уход: панель ещё видна прозрачнеющей, но уже не интерактивна;
        // поле в это время выглядит открытым, aria_expanded — уже false.
        let visible = (self.open || self.closing) && enabled && !self.options.is_empty();
        let closing = visible && !open;
        let style = field_style(&palette, enabled, visible);
        let flags = Rc::new(disabled_flags(&self.options));
        let item_handles = Rc::new(self.item_handles.clone());

        let mut field = div()
            .id(self.id)
            .role(Role::ComboBox)
            .aria_label(self.name.clone())
            .aria_expanded(open)
            .h(px(sizes::CONTROL_H))
            .w(px(self.width))
            .flex()
            .flex_row()
            .items_center()
            .rounded(px(sizes::RADIUS_CONTROL))
            .border_1()
            .border_color(col(style.border))
            .bg(col(style.fill))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .text_color(col(style.fg));
        if selected.is_some() {
            field = field.aria_value(shown.clone());
        }
        if enabled && let Some(focus) = &self.focus {
            field = field.focusable().track_focus(focus);
        }
        // Галочка открытого списка — вверх, как `if open { ChevronUp } else
        // { ArrowDown }` в `select` у `anvil-ui`.
        let chevron = if visible { Icon::ChevronUp } else { Icon::ArrowDown };
        field = field
            .child(
                div().flex_1().overflow_hidden().whitespace_nowrap().text_ellipsis().pl(px(PAD_X)).child(shown.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .ml(px(CHEVRON_GAP))
                    .mr(px(CHEVRON_MARGIN_R))
                    .flex()
                    .items_center()
                    .child(chevron.element(px(CHEVRON_SIZE), col(style.chevron_fg))),
            );

        if enabled {
            let hover_fill = palette.hover;
            let hover_border = palette.border_strong;
            field = field
                .cursor_pointer()
                .hover(move |style| style.bg(col(hover_fill)).border_color(col(hover_border)))
                .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
        }

        // Длинное значение обрежется многоточием; полное — подсказкой, как
        // `on_hover_text(shown)` только при обрезке в `select` у `anvil-ui`.
        if !shown.is_empty() && label_is_cut(text_width(window, &shown, BODY), label_room(self.width)) {
            let hint = shown.clone();
            field =
                field.tooltip(move |_window, cx| AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette })));
        }

        if enabled {
            if let Some(toggle) = &self.toggle {
                let on_click = Rc::clone(toggle);
                field = field.on_click(move |_event, window, cx| on_click(window, cx));
                let handler = Rc::clone(toggle);
                field = field.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| handler(window, cx));
                // UIA Expand/Collapse у ComboBox идёт действиями Expand/Collapse,
                // а не Invoke: без этих обработчиков жест диктора «развернуть»
                // молча ничего не делал. Оба — то же переключение, что и клик.
                let handler = Rc::clone(toggle);
                field = field.on_a11y_action(AccessibleAction::Expand, move |_data, window, cx| handler(window, cx));
                let handler = Rc::clone(toggle);
                field = field.on_a11y_action(AccessibleAction::Collapse, move |_data, window, cx| handler(window, cx));
                if open {
                    // Tab при открытом списке binding диспатчится раньше
                    // клавишных слушателей поля: перехват capture-фазой
                    // FocusNext/FocusPrev закрывает список (через тот же
                    // close-путь, что Escape) и останавливает цикл Tab.
                    let cap_close = self.close.clone();
                    field = field.capture_action::<crate::a11y::FocusNext>(move |_action, window, cx| {
                        if let Some(close) = &cap_close {
                            close(window, cx);
                        }
                        cx.stop_propagation();
                    });
                    let cap_close = self.close.clone();
                    field = field.capture_action::<crate::a11y::FocusPrev>(move |_action, window, cx| {
                        if let Some(close) = &cap_close {
                            close(window, cx);
                        }
                        cx.stop_propagation();
                    });
                }
            }
            let key_flags = Rc::clone(&flags);
            let key_handles = Rc::clone(&item_handles);
            let key_scroll = self.scroll.clone();
            let key_change = self.change.clone();
            let key_close = self.close.clone();
            field = field.on_key_down(move |event: &KeyDownEvent, window, cx| {
                let forward = match event.keystroke.key.as_str() {
                    "down" | "arrowdown" => true,
                    "up" | "arrowup" => false,
                    "escape" if open => {
                        if let Some(close) = &key_close {
                            close(window, cx);
                        }
                        return;
                    }
                    _ => return,
                };
                if closing {
                    // Список уходит: стрелки поля в эти 120 мс молчат —
                    // значение не меняем, фокус не двигаем; щелчок полем
                    // переоткрывает (on_toggle выше продолжает работать).
                    return;
                }
                if open {
                    // Фокус остался на поле при открытом списке: стрелки
                    // переводят его с прокруткой на текущий вариант, выбор
                    // не меняют.
                    if let Some(index) = open_focus_index(&key_flags, selected)
                        && let Some(handle) = key_handles.get(index)
                    {
                        if let Some(scroll) = &key_scroll {
                            scroll.scroll_to_item(child_index(index));
                        }
                        handle.focus(window, cx);
                    }
                    return;
                }
                // Закрытое поле: ↑/↓ меняют значение без списка (собственный
                // обработчик Enter/Space здесь не нужен — их клик
                // синтезирует сам GPUI, см. шапку модуля).
                if let Some(change) = &key_change
                    && let Some(index) = closed_step(&key_flags, selected, forward)
                    && selected != Some(index)
                {
                    change(index, window, cx);
                }
            });
        }

        let mut root = div().flex_none().child(field);
        if visible {
            let entries = entries_from(&self.options, selected);
            let list_width = menu_width(window, self.width, &entries);
            let menu = self
                .menu_template
                .unwrap_or_else(|| Menu::new(palette, self.menu_id, self.name.clone(), entries))
                .open(open)
                .closing(closing)
                .generation(self.generation)
                .anchor_bounds(self.anchor)
                .align(MenuAlign::Start)
                .width(list_width)
                .max_visible_rows(SELECT_ROWS)
                .focus_handles(self.item_handles.clone());
            let menu = match &self.scroll {
                Some(handle) => menu.scroll_handle(handle.clone()),
                None => menu,
            };
            let menu = match &self.container_focus {
                Some(focus) => menu.container_focus(focus.clone()),
                None => menu,
            };
            let menu = match &self.focus {
                Some(focus) => menu.trigger_focus(focus.clone()),
                None => menu,
            };
            root = root.child(menu);
        }
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn option(value: u32, name: &'static str) -> SelectOption<u32> {
        SelectOption::new(value, name)
    }

    #[test]
    fn option_defaults_label_to_name_and_carries_accessors() {
        let plain = option(1, "Светлая");
        assert_eq!(plain.value(), &1);
        assert_eq!(&**plain.name(), "Светлая");
        assert_eq!(&**plain.label_text(), "Светлая", "подпись по умолчанию — то же имя");
        assert!(plain.is_enabled());

        let relabeled = option(2, "Автоматически определять тему оформления по текущей системе").label("Система");
        assert_eq!(
            &**relabeled.name(),
            "Автоматически определять тему оформления по текущей системе",
            "имя не выводится из подписи"
        );
        assert_eq!(&**relabeled.label_text(), "Система");

        let disabled = option(3, "Выпуск (нужен CI)").disabled(true);
        assert!(!disabled.is_enabled());
    }

    #[test]
    fn entries_map_checked_disabled_and_texts() {
        let options = vec![
            option(10, "Светлая"),
            option(20, "Тёмная").label("Тёмная тема"),
            option(30, "Выпуск (нужен CI)").disabled(true),
        ];
        let entries = entries_from(&options, Some(1));
        assert_eq!(entries.len(), 3);
        // Доступность списка — через геттеры MenuItem; отмеченность — полем
        // check в Debug (публичного геттера у Menu его нет сознательно).
        let texts: Vec<String> = entries
            .iter()
            .map(|entry| match entry {
                MenuEntry::Item(item) => format!("{}|{}|{}", item.name(), item.label_text(), item.is_enabled()),
                MenuEntry::Separator => "separator".to_owned(),
            })
            .collect();
        assert_eq!(
            texts,
            ["Светлая|Светлая|true", "Тёмная|Тёмная тема|true", "Выпуск (нужен CI)|Выпуск (нужен CI)|false"]
        );
        let debug = format!("{entries:?}");
        assert_eq!(debug.matches("checked: Some(true)").count(), 1, "галочка ровно у текущего: {debug}");
        assert_eq!(
            debug.matches("checked: Some(false)").count(),
            2,
            "место галочки есть у всех пунктов выбора: {debug}"
        );

        // Значения вне вариантов: галочки нет ни у кого.
        let none = entries_from(&options, None);
        assert_eq!(format!("{none:?}").matches("checked: Some(true)").count(), 0);
    }

    #[test]
    fn closed_arrows_clamp_and_skip_disabled() {
        // Варианты: доступен, отключён, доступен.
        let flags = [false, true, false];
        assert_eq!(closed_step(&flags, Some(0), true), Some(2), "↓ пропускает отключённый");
        assert_eq!(closed_step(&flags, Some(2), true), None, "у нижнего края — остаться, как clamp в anvil-ui");
        assert_eq!(closed_step(&flags, Some(2), false), Some(0), "↑ пропускает отключённый");
        assert_eq!(closed_step(&flags, Some(0), false), None, "у верхнего края — остаться");
        // Текущий сам отключён (значение на недоступном варианте): шаг ищет
        // от его позиции в ту же сторону.
        assert_eq!(closed_step(&flags, Some(1), true), Some(2));
        assert_eq!(closed_step(&flags, Some(1), false), Some(0));
        // Текущего нет (значение вне вариантов): вперёд — первый доступный,
        // назад — последний.
        assert_eq!(closed_step(&flags, None, true), Some(0));
        assert_eq!(closed_step(&flags, None, false), Some(2));
        let leading_off = [true, false, true];
        assert_eq!(closed_step(&leading_off, None, true), Some(1));
        assert_eq!(closed_step(&leading_off, None, false), Some(1));
        // Доступных нет и пустой список: шагать некуда, значения не будет.
        assert_eq!(closed_step(&[true, true], None, true), None);
        assert_eq!(closed_step(&[true, true], Some(0), false), None);
        assert_eq!(closed_step(&[], None, true), None);
        // Один доступный: шаг с него — остаться (None значит «события нет»).
        assert_eq!(closed_step(&[false], Some(0), true), None);
    }

    #[test]
    fn open_focus_lands_on_current_or_first_enabled() {
        let flags = [true, false, false];
        assert_eq!(open_focus_index(&flags, Some(2)), Some(2), "текущий доступен — на него");
        assert_eq!(open_focus_index(&flags, Some(0)), Some(1), "текущий отключён — первый доступный");
        assert_eq!(open_focus_index(&flags, None), Some(1), "текущего нет — первый доступный");
        assert_eq!(open_focus_index(&flags, Some(9)), Some(1), "вне диапазона — первый доступный");
        assert_eq!(open_focus_index(&[true, true], Some(1)), None, "доступных нет — фокусу некуда");
        assert_eq!(open_focus_index(&[], None), None);
    }

    #[test]
    fn scroll_child_index_counts_gap_spacers() {
        // Колонка меню: запись, зазор, запись, зазор… — запись i есть ребёнок 2i,
        // этим индексом прокручивает focus_open_item (как child_index в Menu).
        assert_eq!(child_index(0), 0);
        assert_eq!(child_index(1), 2);
        assert_eq!(child_index(13), 26, "четырнадцатый вариант — ребёнок 26");
    }

    #[test]
    fn field_styles_match_anvil_ui_select() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            let normal = field_style(&p, true, false);
            assert_eq!(normal.fill, p.raised, "dark {dark}: покой — raised");
            assert_eq!(normal.border, p.border);
            assert_eq!(normal.fg, p.text);
            assert_eq!(normal.chevron_fg, p.weak, "галочка в покое — weak");

            let open = field_style(&p, true, true);
            assert_eq!(open.fill, p.hover, "dark {dark}: открытое — hover");
            assert_eq!(open.border, p.border_strong);
            assert_eq!(open.fg, p.text);
            assert_eq!(open.chevron_fg, p.weak);

            let disabled = field_style(&p, false, true);
            assert_eq!(disabled.fill, p.raised, "dark {dark}: недоступное открыто не бывает — плоское");
            assert_eq!(disabled.border, p.border);
            assert_eq!(disabled.fg, p.faint);
            assert_eq!(disabled.chevron_fg, p.faint);
        }
        // Поле — высотой кнопки, радиус — контрола (STYLE §4).
        assert_eq!(sizes::CONTROL_H, 30.0);
        assert_eq!(sizes::RADIUS_CONTROL, 6.0);
        assert_eq!(CHEVRON_SIZE, sizes::ICON_IN_CONTROL);
    }

    #[test]
    fn enabled_field_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for style in [field_style(&p, true, false), field_style(&p, true, true)] {
                    let ratio = contrast(style.fg, style.fill);
                    assert!(ratio >= 4.5, "{} dark {dark}: {ratio:.2}:1", accent.name);
                }
            }
        }
    }

    #[test]
    fn label_room_and_cut_match_anvil_ui() {
        // room = ширина − 12 (текст) − 6 (зазор) − 16 (галочка) − 10 (отступ галочки).
        assert_eq!(label_room(200.0), 200.0 - 44.0);
        assert_eq!(label_room(30.0), 10.0, "не уже 10, как `.max(10.0)` в anvil-ui");
        assert!(!label_is_cut(156.0, 156.0), "впритык влезает — без подсказки");
        assert!(label_is_cut(156.5, 156.0), "длиннее места — многоточие и подсказка");
        assert!(!label_is_cut(0.0, 10.0));
    }

    #[test]
    fn constructor_defaults_and_selected_lookup() {
        let p = Palette::new(false, Accent::default());
        let options = vec![option(1, "Раз"), option(2, "Два"), option(3, "Три")];
        let select = Select::new(p, "theme-select", "theme-select-list", "Тема", options, 2, 220.0);
        assert_eq!(select.id, "theme-select");
        assert_eq!(select.menu_id, "theme-select-list", "панель списка — отдельный id, с полем не сталкивается");
        assert_eq!(&*select.name, "Тема");
        assert_eq!(select.width, 220.0);
        assert!(!select.disabled && !select.open && select.anchor.is_none());
        assert!(
            !select.closing && select.generation == 0 && select.scroll.is_none(),
            "уход и прокрутка ставит вызывающий из MenuState"
        );
        assert_eq!(select.selected_index(), Some(1));
        assert_eq!(select.values, [1, 2, 3]);

        let missing = Select::new(p, "x", "x-list", "Выбор", vec![option(1, "Раз")], 9, 120.0);
        assert_eq!(missing.selected_index(), None, "значение вне вариантов — выбрано ничто, поле пусто");

        let long_list: Vec<SelectOption<u32>> = (0..14).map(|value| option(value, "Вариант")).collect();
        let many = Select::new(p, "many", "many-list", "Много", long_list.clone(), 0, 200.0);
        assert_eq!(SELECT_ROWS, 10);
        assert_eq!(
            entries_from(&long_list, Some(0)).len(),
            14,
            "все варианты в списке; лимит — только видимых строк у Menu"
        );
        assert_eq!(crate::menu::capped_height(&entries_from(&long_list, Some(0)), SELECT_ROWS), {
            2.0 + 2.0 * crate::menu::POPUP_PAD + SELECT_ROWS as f32 * (crate::menu::MENU_ITEM_H + crate::menu::ITEM_GAP)
                - crate::menu::ITEM_GAP
        });
        drop(many);
    }
}
