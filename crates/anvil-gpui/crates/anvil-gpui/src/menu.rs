//! Всплывающее меню действий: поднятый слой (`popup` + `border_strong` +
//! тень) у кнопки-триггера, клавиатура со стрелками и пропуском недоступных
//! пунктов, закрытие по Escape, щелчку мимо и Tab, возврат фокуса на
//! триггер, позиционирование в границах окна и обязательные роли с именами.
//! Это же ядро переиспользуют `select` (список под полем, текущее —
//! галочкой) и `split_button` (меню у кнопки-стрелки): оба — будущие
//! компоненты поверх этого модуля на этапе интеграции.
//!
//! Числа и цвета — те же, что у `menu`/`menu_fit`/`menu_item`/
//! `menu_item_danger`/`menu_check`/`menu_separator` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md` §7: фон `popup`,
//! рамка `border_strong`, тень [`Palette::popup_shadow`], скругление 10
//! ([`sizes::RADIUS_CARD`]), поля 5, пункт 30 ([`sizes::CONTROL_H`]),
//! зазор между пунктами 1, разделитель 9, просвет от кнопки 4, подпись 14,
//! клавиши справа 12.5 `weak`, значок 16 слева. Пункт под курсором —
//! `popup_hover`, опасный — `badge_fill(danger)` (под курсором меняется
//! заливка, не текст: контраст красного на `popup` держит тест палитры).
//! Ширина по самой длинной подписи — [`menu_width`] (та же формула, что
//! в `anvil-ui`: поля 5×2, рамка 2, место значка 34, подпись, клавиши
//! через 16, справа 10); заданная ширина — `.width(px)`.
//!
//! Движение: появление — ступень [`crate::motion::STATE`] (180 мс, кривая
//! `Out`, как появление диалога и меню в `docs/MOTION.md`); уход —
//! ступень [`crate::motion::LEAVE`] (120 мс, кривая `In`) в фазе закрытия
//! ([`MenuState::begin_close`] → [`Menu::closing`]): панель ещё рисуется
//! прозрачнеющей, но обработчиков и фокуса у неё уже нет, поэтому события
//! уход не захватывает. Каждое открытие и каждое закрытие — своё
//! поколение анимации ([`MenuState::generation`]): id анимации не
//! повторяется между показами, и второй показ не наследует законченную
//! анимацию первого. Таймером конца ухода владеет вызывающий (в примере —
//! `cx.spawn` на [`crate::motion::LEAVE`], затем `finish_close`); при
//! «меньше движения» вызывающий закрывает сразу, а GPUI одноразовую
//! анимацию доводит до конечного состояния без кадров — смысл не теряется
//! и в покое кадров нет.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): имя меню и имя
//! каждого пункта — обязательные аргументы конструкторов; роль
//! [`Role::Menu`] ставит [`Menu`], роль пункта — `MenuItem` у обычного и
//! опасного, `MenuItemCheckBox` у пункта выбора ([`MenuItem::check`], там
//! же `aria_toggled`). Недоступный пункт остаётся в дереве с ролью и
//! именем, но без фокуса, курсора-руки и обработчиков; причина
//! недоступности пишется вызывающим в подпись («Выпуск (нужен CI)») —
//! по `STYLE.md` недоступное не прячется. У объединённой ручки фокуса
//! пункта остановок Tab нет сознательно: Tab внутри открытого меню
//! закрывает его и возвращает фокус триггеру (см. ниже), а в цикл Tab
//! окна пункт не попадает — остановка там одна, на кнопке-триггере.
//! Enter/Space на сфокусированном пункте дают ровно одну активацию:
//! клик синтезирует сам GPUI на отпускании клавиши (проверено живым
//! стендом кнопок), собственного обработчика Enter/Space здесь нет —
//! иначе одно нажатие срабатывало бы дважды.
//!
//! Клавиатура (`on_key_down` на пунктах и на самой панели):
//! - ↓/→ — следующий доступный пункт по кругу, ↑/← — предыдущий,
//!   Home/End — первый/последний доступный; недоступные и разделители
//!   пропускаются, фокус при этом не выбирает пункт — только двигается;
//!   у прокручиваемого меню ([`.max_visible_rows`](Menu::max_visible_rows))
//!   стрелки зовут `scroll_to_item` ручки из [`MenuState::scroll_handle`],
//!   поэтому сфокусированный пункт всегда виден, а не остался за краем
//!   прокрутки — диктор ведёт настоящий фокус, и он на экране; UIA
//!   `ScrollIntoView` у пункта поддержан обработчиком на самом пункте
//!   (та же ручка + `window.refresh()`): сам GPUI 0.3 действие
//!   `ScrollIntoView` в дерево не кладёт, но адаптер accesskit_windows
//!   показывает паттерн ScrollItem узлу с этим действием;
//! - Enter/Space — активация сфокусированного пункта (синтезированный
//!   клик GPUI) и Invoke из дерева — в то же ядро [`fire`];
//! - Escape — закрытие, возврат фокуса триггеру и событие `on_close`;
//! - Tab/Shift-Tab — закрытие, возврат фокуса триггеру, событие
//!   `on_close` и `cx.stop_propagation()`, чтобы общий цикл Tab приложения
//!   в этот же такт фокус дальше не унёс. Следующий Tab пойдёт уже от
//!   триггера. Важно (GPUI 0.3): binding Tab диспатчится раньше
//!   `on_key_down` элементов и в bubble-фазе глушит распространение,
//!   поэтому Tab здесь ловится capture-фазой действий
//!   `FocusNext`/`FocusPrev` ([`capture_action`](gpui::InteractiveElement::capture_action)
//!   на пункте и панели), а не клавишным обработчиком; клавишный путь
//!   оставлен для хозяев без биндинга Tab.
//!
//! Позиционирование: панель рисуется `deferred` + `anchored().attach(...)`
//! из GPUI 0.3 — меню встаёт под триггер с просветом 4, а если внизу места
//! нет, `anchored` сам переворачивает его над триггером (выбирая сторону
//! с меньшим переполнением), а прижатие к окну с полем
//! (`snap_to_window_with_margin`) не даёт выйти за края окна даже если
//! меню выше окна. Выравнивание:
//! [`MenuAlign::End`] — правый край меню по правому краю триггера (меню
//! действий и стрелка `split_button`), [`MenuAlign::Start`] — левый край
//! по левому (список `select` под полем). Сбоку от триггера меню не
//! встаёт никогда.
//!
//! Границы триггера берутся не из рендера `Menu` (там их ещё нет), а из
//! состояния [`MenuState`]: вызывающий оборачивает триггер
//! `div().on_children_prepainted(state.capture()).child(trigger)` —
//! GPUI зовёт слушателя после препеинта детей каждый кадр, и слот всегда
//! свежий; клик по кнопке раньше первого кадра случиться не может, поэтому
//! открытому меню границы уже известны. Пока границ нет (открыли
//! программно до первого препеинта), меню в этом кадре пусто и появится
//! следующим — `capture` зовёт `window.refresh()` только при смене
//! границ, поэтому в покое и при неподвижном триггере кадров нет.
//!
//! Закрытие щелчком мимо: вызывающий рисует [`MenuScrim`] под панелью на
//! всё окно — пока меню открыто, триггер им накрыт, поэтому щелчок по
//! триггеру меню не переоткрывает, а закрывает через событие scrim.
//! Пункты scrim не получают: панель — `deferred`, а в интерактивной фазе
//! ещё и `occlude` — мышь под панелью (подложка и элементы окна) выключена,
//! иначе mousedown уходил бы и подложке, закрывая меню до mouseup.
//! Контракт обработчиков: `on_activate` ставит значение/действие и сам
//! решает, закрывать ли меню и куда возвращать фокус (выбор в `select`
//! закрывает и возвращает фокус полю; действие меню обычно закрывает и
//! возвращает фокус триггеру — [`MenuState::close_and_return_focus`]);
//! `on_close` зовётся только за Escape/Tab изнутри панели. Закрытое меню
//! (не открыто и не в уходе) не рисуется вовсе: ни `id`, ни обработчиков,
//! ни hitbox — события проходящих щелчков оно не захватывает.
//!
//! Первый кадр открытия: границы триггера известны из препеинта до клика,
//! `anchored` считает место панели в препеинте этого же кадра, а анимация
//! появления стартует с `delta = 0` — первый кадр полупрозрачен по
//! договорённости, а не «прыгнул не туда»: место сразу конечное.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod menu;
//! pub use menu::{Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, MenuState, menu_width};
//!
//! // состояние вида:
//! //   menu_state: MenuState = MenuState::new(),
//! //   focus_menu_items: Vec<FocusHandle> = entries.iter().map(|_| cx.focus_handle()).collect(),
//!
//! // отрисовка (корень — относительный на всё окно):
//! div().relative().size_full()
//!     .child(div().on_children_prepainted(self.menu_state.capture()).child(trigger_button))
//!     .when(self.menu_state.is_visible(), |root| root
//!         .child(MenuScrim::new("gear-menu-scrim")
//!             .on_dismiss(cx, |this, window, cx| this.menu_state.close_and_return_focus(window, cx)))
//!         .child(Menu::new(palette, "gear-menu", tr(lang, "Настройки"), entries)
//!             .open(self.menu_state.is_open())
//!             .closing(self.menu_state.is_closing())
//!             .generation(self.menu_state.generation())
//!             .anchor_bounds(self.menu_state.anchor())
//!             .align(MenuAlign::End)
//!             .width(menu_width(window, 240.0, &entries))
//!             .scroll_handle(self.menu_state.scroll_handle())
//!             .focus_handles(self.focus_menu_items.clone())
//!             .container_focus(self.focus_menu_container.clone())
//!             .trigger_focus(self.focus_gear.clone())
//!             .on_activate(cx, |this, index, window, cx| this.menu_activated(index, window, cx))
//!             .on_close(cx, |this, _window, cx| this.menu_state.close())))
//! ```
//!
//! Открытие с клавиатуры триггер делает сам: `state.set_open(true)`, затем
//! фокус — на первый доступный пункт ([`focus_edge_item_scrolled`] с той
//! же ручкой прокрутки); без этого фокус остался бы на триггере, и
//! Escape/стрелки меню не услышит (мышь по-прежнему работает: клик по
//! пункту фокусирует его сам GPUI).

use std::cell::RefCell;
use std::rc::Rc;

use gpui::accesskit::Toggled;
use gpui::prelude::*;
use gpui::{
    AccessibleAction, Anchor, AnimationExt, App, Bounds, Context, ElementId, FocusHandle, KeyDownEvent, MouseButton,
    MouseDownEvent, Pixels, Rgba, Role, ScrollHandle, SharedString, TextRun, Window, anchored, deferred, div, point,
    px,
};

use crate::icons::Icon;
use crate::motion::{Curve, Motion};
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, MONO, Role as TextRole};

/// Просвет между триггером и его меню, px (`POPUP_GAP` в `anvil-ui`).
pub const POPUP_GAP: f32 = 4.0;
/// Внутреннее поле всплывающего слоя, px (`POPUP_MARGIN` в `anvil-ui`).
pub const POPUP_PAD: f32 = 5.0;
/// Высота пункта меню, px (`MENU_ITEM` в `anvil-ui`; она же высота кнопки).
pub const MENU_ITEM_H: f32 = sizes::CONTROL_H;
/// Зазор между соседними строками меню, px (`item_spacing.y = 1` в `anvil-ui`).
pub const ITEM_GAP: f32 = 1.0;
/// Высота разделителя между группами пунктов, px (`menu_separator` в `anvil-ui`).
pub const SEPARATOR_H: f32 = 9.0;
/// Отступ повсплывающего слоя от краёв окна, px: ближе к краю `anchored`
/// панель не пододвигает.
pub const WINDOW_EDGE: f32 = 4.0;
/// Место значка (или галочки) слева от подписи в формуле ширины, px:
/// слот 34 в `menu_width` у `anvil-ui` (значок 16 + просветы).
const MARK_SLOT_W: f32 = 34.0;
/// Зазор между подписью пункта и клавишами справа, px (`menu_width` в `anvil-ui`).
const KEYS_GAP: f32 = 16.0;
/// Отступ справа внутри пункта (после клавиш или подписи), px.
const ROW_RIGHT_PAD: f32 = 10.0;
/// Сдвиг значка от левого края пункта, px (`rect.left() + 9` в `menu_row`).
const MARK_X: f32 = 9.0;
/// Размер значка в пункте меню, px ([`sizes::ICON_IN_CONTROL`]).
const MARK_SIZE: f32 = sizes::ICON_IN_CONTROL;
/// Ключ состояния прокручиваемой колонки внутри панели (сдвиг от id меню,
/// чтобы не столкнуться с id пунктов — как PREV-ключи в `choice`).
const SCROLL_KEY: usize = usize::MAX;
/// Приоритет `deferred` панели: выше обычных слоёв окна, но ниже диалогов
/// (тосты и диалоги придут следующими слоями поверх меню).
const DEFERRED_PRIORITY: usize = 1;

/// Цвет GPUI из канала палитры (как `col` у кнопок).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Единое ядро активации пункта: получает его индекс в `entries`.
/// Мышь, Enter/Space (синтезированный клик GPUI) и Invoke идут сюда
/// через [`fire`] — двойной активации быть не может.
type ActivateCore = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Единое ядро закрытия без индекса: Escape/Tab из панели и щелчок по scrим.
pub(crate) type CloseCore = Rc<dyn Fn(&mut Window, &mut App)>;

/// Пункт меню действий. Имя для диктора — обязательный аргумент
/// конструктора ([`MenuItem::new`]); подпись по умолчанию совпадает с
/// именем, но задаётся отдельно (`.label(...)`) и никогда в имя не
/// выводится. Пункт выбора — [`MenuItem::check`]: слот значка у него есть
/// всегда (галочка у выбранного), подписи всех пунктов выбора стоят на
/// одной вертикали.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuItem {
    label: SharedString,
    name: SharedString,
    icon: Option<Icon>,
    shortcut: Option<SharedString>,
    disabled: bool,
    danger: bool,
    /// `Some(checked)` — пункт выбора: галочка и состояние в дереве;
    /// `None` — обычное действие.
    checked: Option<bool>,
}

impl MenuItem {
    /// Обычный пункт с именем `name` для диктора.
    pub fn new(name: impl Into<SharedString>) -> MenuItem {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "пункт меню без имени для диктора");
        MenuItem {
            label: name.clone(),
            name,
            icon: None,
            shortcut: None,
            disabled: false,
            danger: false,
            checked: None,
        }
    }

    /// Пункт выбора (`menu_check` в `anvil-ui`): текущий помечен галочкой,
    /// место галочки есть у всех таких пунктов. Состояние в дереве —
    /// `aria_toggled` у роли `MenuItemCheckBox`.
    pub fn check(name: impl Into<SharedString>, checked: bool) -> MenuItem {
        let mut item = MenuItem::new(name);
        item.checked = Some(checked);
        item
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> MenuItem {
        self.label = label.into();
        self
    }

    /// Значок слева от подписи, сетка 16
    /// ([`sizes::ICON_IN_CONTROL`], как пункты в `anvil-ui`).
    /// Значки — у всех пунктов меню или ни у одного (правило вида,
    /// [`Menu`] слот под значок резервирует только если значок есть хоть
    /// у одного пункта или пункт — выбор).
    pub fn icon(mut self, icon: Icon) -> MenuItem {
        self.icon = Some(icon);
        self
    }

    /// Клавиши справа («F2», «Ctrl+K»): показываются и объявляются
    /// диктору (`aria_keyshortcuts`). Ставить только те, что работают.
    pub fn shortcut(mut self, keys: impl Into<SharedString>) -> MenuItem {
        self.shortcut = Some(keys.into());
        self
    }

    /// Недоступный пункт: виден (`faint`, опасный — тоже `faint`, как в
    /// `menu_row`), но не фокусируется, стрелки его пропускают, обработчики
    /// не вешаются; узел с ролью и именем в дереве остаётся. Причину
    /// вызывающий пишет в подпись («Выпуск (нужен CI)»).
    pub fn disabled(mut self, disabled: bool) -> MenuItem {
        self.disabled = disabled;
        self
    }

    /// Опасный пункт (`menu_item_danger`): красный текст и значок,
    /// под курсором — непрозрачная мягкая красная подложка. По правилу
    /// вида ставится последним, после разделителя.
    pub fn danger(mut self, danger: bool) -> MenuItem {
        self.danger = danger;
        self
    }

    /// Имя для диктора.
    pub fn name(&self) -> &SharedString {
        &self.name
    }

    /// Подпись на экране.
    pub fn label_text(&self) -> &SharedString {
        &self.label
    }

    /// Доступен ли пункт сейчас (не отключён вызывающим).
    pub fn is_enabled(&self) -> bool {
        !self.disabled
    }
}

/// Строка меню: пункт или разделитель групп. Индекс активации — позиция
/// в векторе `entries` (разделители считаются), чтобы обработчик
/// вызывающего однозначно знал, какой пункт нажат.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuEntry {
    /// Пункт действий или выбора.
    Item(MenuItem),
    /// Разделитель между группами (`menu_separator` в `anvil-ui`):
    /// линия `border_strong` высотой 9, не фокусируется и не активируется.
    Separator,
}

impl MenuEntry {
    /// Пункт из готового [`MenuItem`].
    pub fn item(item: MenuItem) -> MenuEntry {
        MenuEntry::Item(item)
    }

    /// Разделитель групп.
    pub fn separator() -> MenuEntry {
        MenuEntry::Separator
    }

    /// Пункт ли это (не разделитель).
    pub fn is_item(&self) -> bool {
        matches!(self, MenuEntry::Item(_))
    }

    /// Доступен ли для фокуса и активации: пункт и не отключён.
    /// Разделитель — никогда.
    pub fn is_enabled(&self) -> bool {
        match self {
            MenuEntry::Item(item) => item.is_enabled(),
            MenuEntry::Separator => false,
        }
    }
}

/// Выравнивание меню у триггера: правым краем (меню действий,
/// `split_button`) или левым краем (`select` под полем). По `STYLE.md`
/// сбоку от триггера меню не встаёт — только под ним или над ним.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MenuAlign {
    /// Левый край меню по левому краю триггера (выпадающий список).
    Start,
    /// Правый край меню по правому краю триггера (меню действий).
    #[default]
    End,
}

/// Углы для `anchored().attach(target, corner).anchor(panel_corner)` при
/// положении под триггером: `(угол триггера, угол панели)`. Сторону при
/// нехватке места внизу переворачивает сам `anchored` (верх вместо низа,
/// со сменой знака просвета) — здесь только точка старта.
pub fn placement_corners(align: MenuAlign) -> (Anchor, Anchor) {
    match align {
        MenuAlign::Start => (Anchor::BottomLeft, Anchor::TopLeft),
        MenuAlign::End => (Anchor::BottomRight, Anchor::TopRight),
    }
}

/// Флаги отключённости по записям: разделитель считается отключённым —
/// стрелки его пропускают тем же кодом, что и недоступные пункты.
fn disabled_flags(entries: &[MenuEntry]) -> Vec<bool> {
    entries.iter().map(|entry| !entry.is_enabled()).collect()
}

/// Первый (или последний) доступный индекс. `None` — доступных нет.
fn edge_index(flags: &[bool], first: bool) -> Option<usize> {
    if first { flags.iter().position(|disabled| !disabled) } else { flags.iter().rposition(|disabled| !disabled) }
}

/// Следующий/предыдущий доступный индекс по кругу от `from`; `from = None`
/// — первый (вперёд) или последний (назад) доступный. Недоступные и
/// разделители пропускаются. `None` — доступных нет вовсе.
fn step_index(flags: &[bool], from: Option<usize>, forward: bool) -> Option<usize> {
    let len = flags.len();
    if len == 0 || flags.iter().all(|disabled| *disabled) {
        return None;
    }
    let Some(from) = from.filter(|index| *index < len) else {
        return edge_index(flags, forward);
    };
    for distance in 1..=len {
        let index = if forward { (from + distance) % len } else { (from + len - distance % len) % len };
        if !flags[index] {
            return Some(index);
        }
    }
    None
}

/// Сработает ли активация пункта `index`: он существует и доступен.
/// Один предикат на все каналы (мышь, Enter/Space, Invoke).
fn activation_target(flags: &[bool], index: usize) -> Option<usize> {
    if index < flags.len() && !flags[index] { Some(index) } else { None }
}

/// Позвать ядро активации, только если пункт доступен.
fn fire(core: &ActivateCore, flags: &[bool], index: usize, window: &mut Window, cx: &mut App) {
    if let Some(index) = activation_target(flags, index) {
        core(index, window, cx);
    }
}

/// Куда ведёт клавиша в открытом меню. Enter/Space сюда нет сознательно:
/// их клик синтезирует сам GPUI на сфокусированном пункте.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    /// Следующий доступный пункт (↓/→).
    Next,
    /// Предыдущий доступный пункт (↑/←).
    Prev,
    /// Первый доступный пункт (Home).
    First,
    /// Последний доступный пункт (End).
    Last,
    /// Закрыть меню и вернуть фокус триггеру (Escape).
    Close,
    /// Закрыть меню и вернуть фокус триггеру, не отдавая событие
    /// общему циклу Tab приложения (Tab/Shift-Tab).
    CloseTab,
}

/// Направление по клавише GPUI (`down`/`up`/`right`/`left` — так их
/// называет платформа; формы со стрелкой вперёд принимаем тоже).
/// Escape и Tab определяются в обработчике по имени и модификаторам
/// отдельно, здесь — только навигация и закрытие.
pub fn menu_key(key: &str) -> Option<MenuKey> {
    match key {
        "down" | "arrowdown" | "right" | "arrowright" => Some(MenuKey::Next),
        "up" | "arrowup" | "left" | "arrowleft" => Some(MenuKey::Prev),
        "home" => Some(MenuKey::First),
        "end" => Some(MenuKey::Last),
        "escape" => Some(MenuKey::Close),
        _ => None,
    }
}

/// Полная высота панели меню с этими записями, px: рамка 1×2, поля 5×2,
/// пункты по 30, разделители по 9, зазор 1 между соседними записями.
/// Пустое меню — только рамка с полями (12).
pub fn menu_height(entries: &[MenuEntry]) -> f32 {
    let rows: f32 = entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Item(_) => MENU_ITEM_H,
            MenuEntry::Separator => SEPARATOR_H,
        })
        .sum();
    let gaps = entries.len().saturating_sub(1) as f32 * ITEM_GAP;
    2.0 + 2.0 * POPUP_PAD + rows + gaps
}

/// Высота панели, когда прокручивается не больше `max_rows` пунктов
/// (`select`: 10 строк без прокрутки, как `SELECT_ROWS` в `anvil-ui`).
/// Та же формула, что `max_height` прокрутки там: внутреность не выше
/// `rows × (пункт + зазор) − зазор`, здесь — плюс поля и рамка панели.
/// `max_rows = 0` — без ограничения (полная высота).
pub fn capped_height(entries: &[MenuEntry], max_rows: usize) -> f32 {
    let full = menu_height(entries);
    if max_rows == 0 {
        return full;
    }
    let inner_cap = max_rows as f32 * (MENU_ITEM_H + ITEM_GAP) - ITEM_GAP;
    let inner = (full - 2.0 - 2.0 * POPUP_PAD).min(inner_cap);
    inner + 2.0 + 2.0 * POPUP_PAD
}

/// Замеченная ширина текста ролью `role` (GPUI кэширует лейауты строк).
fn text_width(window: &Window, text: &SharedString, role: TextRole) -> f32 {
    let run = TextRun { len: text.len(), font: role.font(), ..Default::default() };
    let line = window.text_system().shape_line(text.clone(), role.size_px(), &[run], None);
    f32::from(line.width)
}

/// Ширина меню по подписям на текущем языке (`menu_width` в `anvil-ui`):
/// поля 5×2 + рамка 2 + место значка 34 + самая длинная подпись
/// (14 обычным) с клавишами через 16 (12.5 моноширинным) + справа 10;
/// не уже `floor`. Подписи мерятся, только когда меню открыто, —
/// вызывающий зовёт это при открытом меню.
pub fn menu_width(window: &Window, floor: f32, entries: &[MenuEntry]) -> f32 {
    let widest = entries
        .iter()
        .filter_map(|entry| match entry {
            MenuEntry::Item(item) => {
                let mut width = text_width(window, &item.label, BODY);
                if let Some(keys) = &item.shortcut {
                    width += KEYS_GAP + text_width(window, keys, MONO);
                }
                Some(width)
            }
            MenuEntry::Separator => None,
        })
        .fold(0.0, f32::max);
    floor.max(2.0 * POPUP_PAD + 2.0 + MARK_SLOT_W + widest + ROW_RIGHT_PAD).ceil()
}

/// Есть ли у пунктов служебное место слева (значок у кого-то или пункты
/// выбора): тогда слот 34 у всех строк, иначе подписи у левого поля.
/// В `anvil-ui` формула ширины место значка резервирует всегда, а в пункте
/// без значков подпись начинается с 10 — здесь та же развилка, и ширина
/// от неё не зависит (формула выше).
fn slotted(entries: &[MenuEntry]) -> bool {
    entries.iter().any(|entry| match entry {
        MenuEntry::Item(item) => item.icon.is_some() || item.checked.is_some(),
        MenuEntry::Separator => false,
    })
}

/// Цвета строки меню. `hover_fill = None` — под курсором ничего не
/// меняется (недоступный пункт).
#[derive(Debug, Clone, Copy, PartialEq)]
struct RowStyle {
    fg: Rgba,
    icon_fg: Rgba,
    hover_fill: Option<Rgba>,
}

/// Цвета пункта по `menu_row` в `anvil-ui`: недоступный — `faint`
/// (значок тот же), опасный — `danger` с подложкой `badge_fill(danger)`
/// под курсором, обычный — `text`, значок в покое `weak`, у опасного и
/// под курсором — цветом текста.
fn row_style(palette: &Palette, item: &MenuItem, hovered: bool) -> RowStyle {
    if item.disabled {
        return RowStyle { fg: palette.faint, icon_fg: palette.faint, hover_fill: None };
    }
    if item.danger {
        return RowStyle {
            fg: palette.danger,
            icon_fg: palette.danger,
            hover_fill: Some(palette.badge_fill(palette.danger)),
        };
    }
    RowStyle {
        fg: palette.text,
        icon_fg: if hovered { palette.text } else { palette.weak },
        hover_fill: Some(palette.popup_hover),
    }
}

/// Индекс записи среди прямых детей прокручиваемой колонки меню:
/// запись `i` стоит после `i` разделителей-зазоров, то есть ребёнок
/// `2 × i`. Этим индексом `ScrollHandle::scroll_to_item` прокручивает
/// колонку к сфокусированному пункту.
fn child_index(entry: usize) -> usize {
    entry * 2
}

/// Поставить фокус на первый (`first`) или последний доступный пункт —
/// для открытия меню с клавиатуры. Ручки лежат по одной на запись
/// ([`Menu::focus_handles`]). Возвращает, удалось ли.
pub fn focus_edge_item(
    entries: &[MenuEntry],
    handles: &[FocusHandle],
    first: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    focus_edge_item_scrolled(entries, handles, None, first, window, cx)
}

/// То же с прокруткой: сфокусированный край прокручиваемого меню
/// (`scroll` — [`MenuState::scroll_handle`], тот же, что у компонента)
/// оказывается виден ([`child_index`]).
pub fn focus_edge_item_scrolled(
    entries: &[MenuEntry],
    handles: &[FocusHandle],
    scroll: Option<&ScrollHandle>,
    first: bool,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let flags = disabled_flags(entries);
    let Some(index) = edge_index(&flags, first) else { return false };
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

/// Состояние всплывающего меню в виде программы: открыто ли, границы
/// триггера из последнего препеинта и ручка фокуса триггера, которой
/// закрытие возвращает фокус. Набор само состояние приложения не хранит —
/// значения здесь только про меню (`docs/GPUI-KIT.md` §3.3).
#[derive(Default)]
pub struct MenuState {
    open: bool,
    /// Идёт ли уход по [`crate::motion::LEAVE`]: панель ещё рисуется,
    /// но уже без обработчиков и фокуса.
    closing: bool,
    /// Поколение показа: растёт на каждое открытие и каждое начало
    /// ухода, чтобы id анимаций появления и ухода не повторялись
    /// между показами (см. [`Menu::generation`]).
    generation: usize,
    anchor: Rc<RefCell<Option<Bounds<Pixels>>>>,
    trigger_focus: Option<FocusHandle>,
    /// Ручка прокрутки длинного меню: живёт здесь, а не в компоненте, —
    /// созданная на каждый кадр ручка сбрасывала бы смещение прокрутки.
    scroll: ScrollHandle,
}

impl MenuState {
    /// Закрытое меню без границ и без ручки триггера.
    pub fn new() -> MenuState {
        MenuState::default()
    }

    /// Открыто ли меню сейчас (фаза ухода — не «открыто»).
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Идёт ли уход анимацией: панель рисуется прозрачнеющей, событий
    /// не захватывает.
    pub fn is_closing(&self) -> bool {
        self.closing
    }

    /// Видимо ли меню сейчас (открыто или в уходе) — условие, под
    /// которым вызывающий рисует scrim и панель.
    pub fn is_visible(&self) -> bool {
        self.open || self.closing
    }

    /// Текущее поколение показа для [`Menu::generation`].
    pub fn generation(&self) -> usize {
        self.generation
    }

    /// Ручка прокрутки для [`Menu::scroll_handle`]: та же на все кадры,
    /// поэтому смещение прокрутки между кадрами не прыгает.
    pub fn scroll_handle(&self) -> ScrollHandle {
        self.scroll.clone()
    }

    /// Открыть/закрыть меню мгновенно. Открытие из любого состояния
    /// (в том числе посреди ухода) — новое поколение и сброс ухода;
    /// закрытие через `set_open(false)` — сразу закрыто, без ухода.
    /// Границы триггера при этом не сбрасываются: следующий показ
    /// встанет туда же, где триггер сейчас (слот обновляет препеинт).
    pub fn set_open(&mut self, open: bool) {
        if open && !self.open {
            self.generation += 1;
            self.closing = false;
        }
        if !open {
            self.closing = false;
        }
        self.open = open;
    }

    /// Переключить состояние (щелчок по триггеру).
    pub fn toggle(&mut self) {
        self.set_open(!self.open);
    }

    /// Начать уход: меню перестаёт быть открытым, но панель остаётся
    /// видимой на длительность [`crate::motion::LEAVE`]
    /// ([`Menu::closing`]); завершает уход вызывающий —
    /// [`finish_close`](Self::finish_close) по таймеру либо сразу при
    /// «меньше движения». Повторный вызов в уходе — без эффекта и без
    /// нового поколения (анимация ухода не перезапускается).
    pub fn begin_close(&mut self) {
        if self.open {
            self.open = false;
            self.closing = true;
            self.generation += 1;
        }
    }

    /// Завершить уход: панель больше не рисуется.
    pub fn finish_close(&mut self) {
        self.closing = false;
    }

    /// Закрыть меню без возврата фокуса и без ухода (фокус уже ушёл
    /// по делу: выбор в `select` — фокус полю, либо уход не нужен).
    pub fn close(&mut self) {
        self.open = false;
        self.closing = false;
    }

    /// Последние границы триггера из препеинта; `None` — триггер ещё
    /// ни разу не отрисован.
    pub fn anchor(&self) -> Option<Bounds<Pixels>> {
        *self.anchor.borrow()
    }

    /// Запомнить границы триггера явно (альтернатива [`capture`](Self::capture)
    /// для хозяев, меряющих своим `canvas`).
    pub fn capture_anchor(&self, bounds: Bounds<Pixels>) {
        *self.anchor.borrow_mut() = Some(bounds);
    }

    /// Слушатель для `div().on_children_prepainted(state.capture())` вокруг
    /// триггера: запоминает границы первого ребёнка; при смене зовёт
    /// `window.refresh()`, чтобы открытое меню переехало за триггером
    /// уже в этом кадре. Подвижный триггер при неподвижных границах
    /// refresh не просит — в покое кадров нет.
    pub fn capture(&self) -> impl Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App) + 'static {
        let anchor = Rc::clone(&self.anchor);
        move |bounds, window, _cx| {
            let Some(first) = bounds.first().copied() else { return };
            let changed = {
                let mut slot = anchor.borrow_mut();
                let changed = *slot != Some(first);
                *slot = Some(first);
                changed
            };
            if changed {
                window.refresh();
            }
        }
    }

    /// Ручка фокуса кнопки-триггера: на неё возвращает фокус
    /// [`close_and_return_focus`](Self::close_and_return_focus) и
    /// закрытие по Escape/Tab изнутри панели ([`Menu::trigger_focus`]
    /// принимает ту же ручку компоненту).
    pub fn bind_trigger_focus(&mut self, focus: FocusHandle) {
        self.trigger_focus = Some(focus);
    }

    /// Вернуть фокус триггеру, если ручка привязана.
    pub fn return_focus(&self, window: &mut Window, cx: &mut App) {
        if let Some(handle) = &self.trigger_focus {
            handle.focus(window, cx);
        }
    }

    /// Закрыть меню и вернуть фокус триггеру одним шагом — контракт
    /// обработчиков после активации и щелчка мимо.
    pub fn close_and_return_focus(&mut self, window: &mut Window, cx: &mut App) {
        self.close();
        self.return_focus(window, cx);
    }
}

/// Обёртка над слабой ссылкой на вид программы (`docs/GPUI-KIT.md` §3.2):
/// ядро активации уходит в обработчик с индексом пункта.
fn activate_core<V>(
    cx: &Context<V>,
    handler: impl FnMut(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
) -> ActivateCore
where
    V: 'static,
{
    let handler = Rc::new(RefCell::new(handler));
    let view = cx.entity().downgrade();
    Rc::new(move |index, window, cx| {
        let handler = Rc::clone(&handler);
        let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, index, window, cx));
    })
}

/// Та же обёртка для закрытия без индекса.
fn close_core<V>(cx: &Context<V>, handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static) -> CloseCore
where
    V: 'static,
{
    let handler = Rc::new(RefCell::new(handler));
    let view = cx.entity().downgrade();
    Rc::new(move |window, cx| {
        let handler = Rc::clone(&handler);
        let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, window, cx));
    })
}

/// Закрытие изнутри панели (Escape/Tab): вернуть фокус триггеру и
/// позвать обработчик закрытия вызывающего — в этом порядке, чтобы
/// обработчик мог ещё что-то решить до перерисовки.
fn close_from_inside(
    trigger_focus: &Option<FocusHandle>,
    close: &Option<CloseCore>,
    stop_tab: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(handle) = trigger_focus {
        handle.focus(window, cx);
    }
    if let Some(close) = close {
        close(window, cx);
    }
    if stop_tab {
        cx.stop_propagation();
    }
}

/// Обработчик клавиш пункта или панели: стрелки двигают фокус (не
/// выбирают), Home/End — к краям, Escape/Tab закрывают. `from` — индекс
/// сфокусированной записи (`None` — фокус на самой панели).
#[allow(clippy::too_many_arguments)]
fn on_menu_key(
    event: &KeyDownEvent,
    from: Option<usize>,
    flags: &[bool],
    handles: &[FocusHandle],
    scroll: &Option<ScrollHandle>,
    trigger_focus: &Option<FocusHandle>,
    close: &Option<CloseCore>,
    window: &mut Window,
    cx: &mut App,
) {
    if event.keystroke.key == "tab" {
        close_from_inside(trigger_focus, close, true, window, cx);
        return;
    }
    let Some(key) = menu_key(&event.keystroke.key) else { return };
    // Сфокусированный пункт обязан остаться виден: в прокручиваемом меню
    // фокус без прокрутки уехал бы за край, и видимый курсор потерялся бы.
    let focus_target = |target: usize, window: &mut Window, cx: &mut App| {
        if let Some(handle) = handles.get(target) {
            if let Some(scroll) = scroll {
                scroll.scroll_to_item(child_index(target));
            }
            handle.focus(window, cx);
        }
    };
    match key {
        MenuKey::Next | MenuKey::Prev => {
            if let Some(target) = step_index(flags, from, key == MenuKey::Next) {
                focus_target(target, window, cx);
            }
        }
        MenuKey::First | MenuKey::Last => {
            if let Some(target) = edge_index(flags, key == MenuKey::First) {
                focus_target(target, window, cx);
            }
        }
        MenuKey::Close => close_from_inside(trigger_focus, close, false, window, cx),
        MenuKey::CloseTab => close_from_inside(trigger_focus, close, true, window, cx),
    }
}

/// Всплывающее меню действий у триггера. Имя меню — обязательный аргумент
/// конструктора; палитра обязательна, как у кнопок набора. Панель
/// рисуется, только когда меню видимо ([`.open(true)`](Menu::open) или
/// фаза ухода [`.closing(true)`](Menu::closing)) и границы триггера
/// известны ([`.anchor_bounds(..)`](Menu::anchor_bounds) из
/// [`MenuState::anchor`]); в остальных случаях — пустой элемент без id,
/// обработчиков и hitbox: закрытое меню события не захватывает.
#[derive(gpui::IntoElement)]
pub struct Menu {
    palette: Palette,
    id: &'static str,
    name: SharedString,
    entries: Vec<MenuEntry>,
    open: bool,
    closing: bool,
    generation: usize,
    anchor_bounds: Option<Bounds<Pixels>>,
    align: MenuAlign,
    width: Option<f32>,
    max_visible_rows: usize,
    scroll_handle: Option<ScrollHandle>,
    focus_handles: Vec<FocusHandle>,
    container_focus: Option<FocusHandle>,
    trigger_focus: Option<FocusHandle>,
    activate: Option<ActivateCore>,
    close: Option<CloseCore>,
}

/// Ключ анимации панели по поколению показа и фазе: появление — чётное
/// поколение ×2, уход — нечётное ×2+1. Разные показы и фазы не делят id,
/// поэтому анимация всегда стартует заново, а не наследует конечное
/// значение прошлого показа.
fn animation_key(generation: usize, closing: bool) -> usize {
    generation.saturating_mul(2).saturating_add(closing as usize)
}

impl Menu {
    /// Меню с обязательными палитрой, `id` и именем для диктора
    /// («Настройки», «Действия», «Профили»).
    pub fn new(palette: Palette, id: &'static str, name: impl Into<SharedString>, entries: Vec<MenuEntry>) -> Menu {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "меню без имени для диктора: {id}");
        Menu {
            palette,
            id,
            name,
            entries,
            open: false,
            closing: false,
            generation: 0,
            anchor_bounds: None,
            align: MenuAlign::End,
            width: None,
            max_visible_rows: 0,
            scroll_handle: None,
            focus_handles: Vec::new(),
            container_focus: None,
            trigger_focus: None,
            activate: None,
            close: None,
        }
    }

    /// Открыто ли меню: закрытое не рисуется вовсе (ни якорь, ни ширина
    /// не нужны — подписи не мерятся на каждый кадр закрытого списка).
    pub fn open(mut self, open: bool) -> Menu {
        self.open = open;
        self
    }

    /// Фаза ухода ([`MenuState::is_closing`]): панель рисуется
    /// прозрачнеющей за [`crate::motion::LEAVE`], но пункты без фокуса,
    /// курсора и обработчиков — события в уходе не захватываются.
    pub fn closing(mut self, closing: bool) -> Menu {
        self.closing = closing;
        self
    }

    /// Поколение показа из [`MenuState::generation`]: ключ анимаций
    /// появления и ухода ([`animation_key`]).
    pub fn generation(mut self, generation: usize) -> Menu {
        self.generation = generation;
        self
    }

    /// Ручка прокрутки прокручиваемого меню из
    /// [`MenuState::scroll_handle`] — одна на все кадры. Без неё
    /// прокрутка стрелок не работает (ручка на кадр смещение сбрасывает).
    pub fn scroll_handle(mut self, handle: ScrollHandle) -> Menu {
        self.scroll_handle = Some(handle);
        self
    }

    /// Границы триггера в координатах окна — из [`MenuState::anchor`].
    /// Без них открытое меню не рисуется (см. шапку модуля).
    pub fn anchor_bounds(mut self, bounds: Option<Bounds<Pixels>>) -> Menu {
        self.anchor_bounds = bounds;
        self
    }

    /// Выравнивание у триггера; по умолчанию [`MenuAlign::End`]
    /// (правый край по правому, как меню действий в `anvil-ui`).
    pub fn align(mut self, align: MenuAlign) -> Menu {
        self.align = align;
        self
    }

    /// Заданная ширина панели, px (`menu(.., ширина, ..)` в `anvil-ui`).
    /// Без неё ширина — по содержимому; вызывающий подгоняет её
    /// [`menu_width`] под самую длинную подпись.
    pub fn width(mut self, px: f32) -> Menu {
        self.width = Some(px.max(0.0));
        self
    }

    /// Не больше `rows` пунктов видно без прокрутки (`select`: 10, как
    /// `SELECT_ROWS` в `anvil-ui`); дальше содержимое прокручивается.
    /// `0` — без ограничения.
    pub fn max_visible_rows(mut self, rows: usize) -> Menu {
        self.max_visible_rows = rows;
        self
    }

    /// Ручка фокуса на каждую запись `entries` (разделители и отключённые
    /// ручку не используют), из состояния вида. Создавать НЕ через
    /// `tab_stop_handle`: остановка Tab у меню одна — на триггере; обычная
    /// `cx.focus_handle()` фокус держит, в цикл Tab не попадает.
    /// Включённый пункт без ручки — ошибка в отладочной сборке.
    pub fn focus_handles(mut self, handles: Vec<FocusHandle>) -> Menu {
        self.focus_handles = handles;
        self
    }

    /// Ручка фокуса самой панели (не остановка Tab): на ней фокус может
    /// держать мышь после щелчка по полям меню, и оттуда стрелки/Escape
    /// по-прежнему работают — обработчик висит на панели целиком.
    pub fn container_focus(mut self, focus: FocusHandle) -> Menu {
        self.container_focus = Some(focus);
        self
    }

    /// Ручка фокуса триггера: Escape и Tab изнутри меню возвращают фокус
    /// на неё (и зовут [`on_close`](Menu::on_close)). После активации
    /// фокус возвращает обработчик вызывающего — он решает, куда.
    pub fn trigger_focus(mut self, focus: FocusHandle) -> Menu {
        self.trigger_focus = Some(focus);
        self
    }

    /// Обработчик активации пункта: зовётся ровно один раз на выбор —
    /// мышью, Enter/Space и Invoke. Индекс — позиция в `entries`.
    /// Контракт: обработчик сам закрывает меню (обычно
    /// [`MenuState::close_and_return_focus`]) и решает судьбу фокуса.
    pub fn on_activate<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
    ) -> Menu
    where
        V: 'static,
    {
        self.activate = Some(activate_core(cx, handler));
        self
    }

    /// Обработчик закрытия по Escape/Tab изнутри панели. Сюда же
    /// вызывающий обычно закрывает через [`MenuState::close`] —
    /// фокус триггеру компонент уже вернул до вызова.
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Menu
    where
        V: 'static,
    {
        self.close = Some(close_core(cx, handler));
        self
    }
}

impl RenderOnce for Menu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let interactive = self.open && !self.closing;
        let Some(anchor) = self.anchor_bounds.filter(|_| self.open || self.closing) else {
            return div().into_any_element();
        };
        let palette = self.palette;
        let flags = Rc::new(disabled_flags(&self.entries));
        let handles = Rc::new(self.focus_handles.clone());
        let slot_w = if slotted(&self.entries) { MARK_SLOT_W } else { ROW_RIGHT_PAD };
        let close_on_key = self.close.clone();
        let trigger_on_key = self.trigger_focus.clone();
        let scroll = self.scroll_handle.clone();

        // Колонка всегда stateful (id нужен прокрутке; без лимита строк
        // id просто идентифицирует элемент, overflow не включается).
        let mut column = div().id(ElementId::named_usize(self.id, SCROLL_KEY)).flex().flex_col();
        if self.max_visible_rows > 0 {
            column = match &scroll {
                Some(handle) => column.overflow_y_scroll().track_scroll(handle),
                None => column.overflow_y_scroll(),
            };
            column = column.h(px(capped_height(&self.entries, self.max_visible_rows) - 2.0 - 2.0 * POPUP_PAD));
        }

        for (index, entry) in self.entries.iter().enumerate() {
            if index > 0 {
                column = column.child(div().flex_none().h(px(ITEM_GAP)));
            }
            match entry {
                MenuEntry::Separator => {
                    column = column.child(
                        div()
                            .flex_none()
                            .h(px(SEPARATOR_H))
                            .flex()
                            .items_center()
                            .px(px(6.0))
                            .child(div().w_full().h(px(1.0)).bg(col(palette.border_strong))),
                    );
                }
                MenuEntry::Item(item) => {
                    debug_assert!(
                        item.disabled || handles.get(index).is_some(),
                        "пункт меню {} без ручки фокуса: передайте .focus_handles(cx.focus_handle() на запись)",
                        self.id
                    );
                    let enabled = !item.disabled;
                    let style = row_style(&palette, item, false);
                    let checked = item.checked;
                    let mut row = div()
                        .id(ElementId::named_usize(self.id, index))
                        .flex_none()
                        .h(px(MENU_ITEM_H))
                        .flex()
                        .flex_row()
                        .items_center()
                        .rounded(px(sizes::RADIUS_CONTROL))
                        .font(BODY.font())
                        .text_size(BODY.size_px())
                        .text_color(col(style.fg));
                    // Роль и имя — у каждого пункта, включая недоступный:
                    // без id и роли узел в дерево не попадает вовсе.
                    row = match checked {
                        Some(is_checked) => row
                            .role(Role::MenuItemCheckBox)
                            .aria_label(item.name.clone())
                            .aria_toggled(Toggled::from(is_checked)),
                        None => row.role(Role::MenuItem).aria_label(item.name.clone()),
                    };
                    if let Some(keys) = &item.shortcut {
                        row = row.aria_keyshortcuts(keys.clone());
                    }
                    // Место значка/галочки: слот резервируется у всех строк,
                    // подпись у выбранного и у соседей — на одной вертикали.
                    let mark = match (item.checked, item.icon) {
                        (Some(true), _) => Some(Icon::Check),
                        (_, Some(icon)) => Some(icon),
                        (Some(false), None) | (None, None) => None,
                    };
                    // Значок под курсором светлеет до `text`, как
                    // `icon_button` в `anvil-ui`: значок — canvas с
                    // запечённым цветом, поэтому hover-цвет рисуется
                    // вторым слоем по `group_hover` (как `IconButton`),
                    // без слушателей и перерисовки от приложения.
                    let mark_group = format!("menu-mark-{}-{index}", self.id);
                    let mut mark_slot = div().flex_none().w(px(slot_w)).flex().items_center();
                    if let Some(icon) = mark {
                        let hover_fg = row_style(&palette, item, true).icon_fg;
                        let mut icon_box = div()
                            .relative()
                            .ml(px(MARK_X))
                            .w(px(MARK_SIZE))
                            .h(px(MARK_SIZE))
                            .child(icon.element(px(MARK_SIZE), col(style.icon_fg)));
                        if enabled && interactive {
                            icon_box = icon_box.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .opacity(0.0)
                                    .group_hover(SharedString::from(mark_group.clone()), |s| s.opacity(1.0))
                                    .child(icon.element(px(MARK_SIZE), col(hover_fg))),
                            );
                        }
                        mark_slot = mark_slot.child(icon_box);
                    }
                    if enabled && interactive && mark.is_some() {
                        row = row.group(SharedString::from(mark_group));
                    }
                    row = row.child(mark_slot);
                    row = row.child(
                        div().flex_1().overflow_hidden().whitespace_nowrap().text_ellipsis().child(item.label.clone()),
                    );
                    if let Some(keys) = &item.shortcut {
                        row = row.child(
                            div()
                                .flex_none()
                                .ml(px(KEYS_GAP))
                                .mr(px(ROW_RIGHT_PAD))
                                .font(MONO.font())
                                .text_size(MONO.size_px())
                                .text_color(col(if enabled { palette.weak } else { palette.faint }))
                                .child(keys.clone()),
                        );
                    } else {
                        row = row.child(div().flex_none().w(px(ROW_RIGHT_PAD)));
                    }

                    if enabled && interactive {
                        row = row.cursor_pointer();
                        if let Some(hover_fill) = style.hover_fill {
                            row = row.hover(move |s| s.bg(col(hover_fill)));
                        }
                        if handles.get(index).is_some() {
                            let focus_color = palette.accent_text;
                            row = row.focus_visible(move |s| s.border_2().border_color(col(focus_color)));
                        }
                        row = enabled_row(
                            row,
                            index,
                            Rc::clone(&flags),
                            Rc::clone(&handles),
                            scroll.clone(),
                            self.trigger_focus.clone(),
                            self.close.clone(),
                            self.activate.clone(),
                        );
                    }
                    column = column.child(row);
                }
            }
        }

        let (corner, panel_corner) = placement_corners(self.align);
        let mut panel = div()
            .id(self.id)
            .role(Role::Menu)
            .aria_label(self.name.clone())
            .flex()
            .flex_col()
            .p(px(POPUP_PAD))
            .rounded(px(sizes::RADIUS_CARD))
            .bg(col(palette.popup))
            .border_1()
            .border_color(col(palette.border_strong))
            .shadow(vec![palette.popup_shadow()])
            .child(column);
        // Панель перекрывает мышь под собой, как диалог: без occlude её
        // пункты — Normal-хитбоксы, и mousedown одновременно получают
        // подложка (закрывает меню до mouseup) и элементы под панелью —
        // клик по пункту не синтезируется, а уходит вниз.
        if interactive {
            panel = panel.occlude();
        }
        // Фокус листьев панели: стрелки с samej панели (фокус на ней) ведут
        // к краям; Escape/Tab здесь — тот же путь, что у пунктов. В уходе
        // панели фокуса и клавиш нет вовсе.
        if interactive && (self.container_focus.is_some() || self.close.is_some() || self.trigger_focus.is_some()) {
            if let Some(handle) = &self.container_focus {
                panel = panel.focusable().track_focus(handle);
            }
            let panel_flags = Rc::clone(&flags);
            let panel_handles = Rc::clone(&handles);
            let panel_close = close_on_key.clone();
            let panel_trigger = trigger_on_key.clone();
            let panel_scroll = scroll.clone();
            let cap_trigger_next = panel_trigger.clone();
            let cap_close_next = panel_close.clone();
            let cap_trigger_prev = panel_trigger.clone();
            let cap_close_prev = panel_close.clone();
            panel = panel.on_key_down(move |event: &KeyDownEvent, window, cx| {
                on_menu_key(
                    event,
                    None,
                    &panel_flags,
                    &panel_handles,
                    &panel_scroll,
                    &panel_trigger,
                    &panel_close,
                    window,
                    cx,
                );
            });
            // Тот же перехват Tab capture-фазой, что у пунктов: фокус на
            // самой панели Tab тоже закрывает меню, а не уходит в цикл.
            panel = panel.capture_action::<crate::a11y::FocusNext>(move |_action, window, cx| {
                close_from_inside(&cap_trigger_next, &cap_close_next, true, window, cx);
            });
            panel = panel.capture_action::<crate::a11y::FocusPrev>(move |_action, window, cx| {
                close_from_inside(&cap_trigger_prev, &cap_close_prev, true, window, cx);
            });
        }
        if let Some(width) = self.width {
            panel = panel.w(px(width));
        }
        if self.max_visible_rows > 0 {
            panel = panel.h(px(capped_height(&self.entries, self.max_visible_rows)));
        }
        // Появление — STATE/Out прозрачностью вверх, уход — LEAVE/In
        // прозрачностью вниз; ключ — по поколению, чтобы второй показ
        // не наследовал законченную анимацию. Reduced motion: GPUI
        // доводит одноразовые анимации до конца без кадров, но здесь
        // анимацию не навешиваем вовсе — панель сразу в конечном виде,
        // а уход при reduced завершает вызывающий мгновенно.
        let panel = if Motion::reduced(cx) {
            panel.into_any_element()
        } else if self.closing {
            panel
                .with_animation(
                    ElementId::named_usize(self.id, animation_key(self.generation, true)),
                    crate::motion::animation(crate::motion::LEAVE, Curve::In),
                    move |el, delta| el.opacity(1.0 - delta),
                )
                .into_any_element()
        } else {
            panel
                .with_animation(
                    ElementId::named_usize(self.id, animation_key(self.generation, false)),
                    crate::motion::animation(crate::motion::STATE, Curve::Out),
                    move |el, delta| el.opacity(delta),
                )
                .into_any_element()
        };
        deferred(
            anchored()
                .attach(anchor, corner)
                .anchor(panel_corner)
                .offset(point(px(0.0), px(POPUP_GAP)))
                .snap_to_window_with_margin(px(WINDOW_EDGE))
                .child(panel),
        )
        .with_priority(DEFERRED_PRIORITY)
        .into_any_element()
    }
}

/// Подвесить на доступный пункт фокус, курсор-руку и каналы в одно ядро:
/// клик мыши и синтезированный Enter/Space, Invoke и стрелки. Enter/Space
/// своего обработчика не имеют (клик синтезирует GPUI) — одна клавиша,
/// одна активация; стрелки только двигают фокус, пункт не выбирая.
#[allow(clippy::too_many_arguments)]
fn enabled_row(
    mut element: gpui::Stateful<gpui::Div>,
    index: usize,
    flags: Rc<Vec<bool>>,
    handles: Rc<Vec<FocusHandle>>,
    scroll: Option<ScrollHandle>,
    trigger_focus: Option<FocusHandle>,
    close: Option<CloseCore>,
    activate: Option<ActivateCore>,
) -> gpui::Stateful<gpui::Div> {
    if let Some(handle) = handles.get(index) {
        element = element.focusable().track_focus(handle);
    }
    if let Some(core) = activate.clone() {
        let click_flags = Rc::clone(&flags);
        let on_click = Rc::clone(&core);
        element = element.on_click(move |_event, window, cx| {
            fire(&on_click, &click_flags, index, window, cx);
        });
        let invoke_flags = Rc::clone(&flags);
        let on_invoke = Rc::clone(&core);
        element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
            fire(&on_invoke, &invoke_flags, index, window, cx);
        });
    }
    // Штатный UIA ScrollIntoView у пункта: GPUI 0.3 сам действие
    // ScrollIntoView в дерево не кладёт (контейнер прокрутки его не
    // добавляет), но обработчик на пункте делает паттерн поддержанным
    // адаптером accesskit_windows — вызов диктора прокручивает список
    // к этому пункту той же ручкой, что стрелки.
    if let Some(scroll_handle) = &scroll {
        let on_scroll_into_view = scroll_handle.clone();
        element = element.on_a11y_action(AccessibleAction::ScrollIntoView, move |_data, window, _cx| {
            on_scroll_into_view.scroll_to_item(child_index(index));
            // `scroll_to_item` только ставит активный пункт: без refresh
            // следующего кадра не будет, и действие диктора останется
            // невидимым ровно до следующего по любому поводу кадра.
            window.refresh();
        });
    }
    let key_flags = Rc::clone(&flags);
    let key_handles = Rc::clone(&handles);
    // Tab в GPUI 0.3 диспатчится binding-ом раньше клавишных слушателей
    // и глушит распространение в bubble-фазе: перехватываем FocusNext/
    // FocusPrev capture-фазой действия, до цикла Tab приложения.
    let cap_trigger_next = trigger_focus.clone();
    let cap_close_next = close.clone();
    let cap_trigger_prev = trigger_focus.clone();
    let cap_close_prev = close.clone();
    element = element.on_key_down(move |event: &KeyDownEvent, window, cx| {
        on_menu_key(event, Some(index), &key_flags, &key_handles, &scroll, &trigger_focus, &close, window, cx);
    });
    element = element.capture_action::<crate::a11y::FocusNext>(move |_action, window, cx| {
        close_from_inside(&cap_trigger_next, &cap_close_next, true, window, cx);
    });
    element = element.capture_action::<crate::a11y::FocusPrev>(move |_action, window, cx| {
        close_from_inside(&cap_trigger_prev, &cap_close_prev, true, window, cx);
    });
    element
}

/// Прозрачная подложка на всё окно под открытым меню: щелчок по ней —
/// закрытие ([`MenuState::close_and_return_focus`] в обработчике
/// вызывающего). Пока меню открыто, подложка накрывает и триггер,
/// поэтому щелчок по триггеру не «переоткрывает» меню через его
/// собственный toggle, а честно закрывает. Панель меню — `deferred`
/// выше подложки, её пункты щелчки получают сами.
#[derive(gpui::IntoElement)]
pub struct MenuScrim {
    id: &'static str,
    dismiss: Option<CloseCore>,
}

impl MenuScrim {
    /// Подложка с `id` узла; обработчик — обязательная часть контракта:
    /// без него подложка только перекрывает экран.
    pub fn new(id: &'static str) -> MenuScrim {
        MenuScrim { id, dismiss: None }
    }

    /// Закрытие по левому щелчку мимо меню (`docs/GPUI-KIT.md`: Esc и
    /// щелчок мимо закрывают; фокус обработчик возвращает сам).
    pub fn on_dismiss<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> MenuScrim
    where
        V: 'static,
    {
        self.dismiss = Some(close_core(cx, handler));
        self
    }
}

impl RenderOnce for MenuScrim {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let mut element = div().id(self.id).absolute().inset_0();
        if let Some(dismiss) = self.dismiss {
            element = element.on_mouse_down(MouseButton::Left, move |_event: &MouseDownEvent, window, cx| {
                dismiss(window, cx);
            });
        }
        element
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn item(name: &'static str) -> MenuEntry {
        MenuEntry::item(MenuItem::new(name))
    }

    fn bounds(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), gpui::size(px(w), px(h)))
    }

    #[test]
    fn arrows_skip_disabled_and_separators_wrapping() {
        // Пункт, отключён, разделитель, пункт.
        let entries = vec![
            item("Открыть"),
            MenuEntry::item(MenuItem::new("Выпуск (нужен CI)").disabled(true)),
            MenuEntry::separator(),
            item("Удалить"),
        ];
        let flags = disabled_flags(&entries);
        assert_eq!(flags, [false, true, true, false]);
        assert_eq!(step_index(&flags, Some(0), true), Some(3), "↓ пропускает недоступный и разделитель");
        assert_eq!(step_index(&flags, Some(3), true), Some(0), "↓ по кругу");
        assert_eq!(step_index(&flags, Some(0), false), Some(3), "↑ по кругу назад");
        assert_eq!(step_index(&flags, Some(3), false), Some(0));
        assert_eq!(step_index(&flags, None, true), Some(0), "без фокуса — первый доступный");
        assert_eq!(step_index(&flags, None, false), Some(3), "без фокуса назад — последний доступный");
        assert_eq!(edge_index(&flags, true), Some(0));
        assert_eq!(edge_index(&flags, false), Some(3));
    }

    #[test]
    fn nowhere_to_go_without_enabled_items() {
        let entries = vec![
            MenuEntry::item(MenuItem::new("А").disabled(true)),
            MenuEntry::separator(),
            MenuEntry::item(MenuItem::new("Б").disabled(true)),
        ];
        let flags = disabled_flags(&entries);
        assert_eq!(step_index(&flags, Some(0), true), None, "доступных нет — стрелки молчат");
        assert_eq!(edge_index(&flags, true), None);
        assert_eq!(step_index(&[], None, true), None);
        // Один доступный: цель стрелки — он сам, но активации это не даёт.
        let one = vec![item("Единственный")];
        let one_flags = disabled_flags(&one);
        assert_eq!(step_index(&one_flags, Some(0), true), Some(0));
    }

    #[test]
    fn activation_needs_existing_enabled_item() {
        let entries = vec![item("А"), MenuEntry::separator(), MenuEntry::item(MenuItem::new("Б").disabled(true))];
        let flags = disabled_flags(&entries);
        assert_eq!(activation_target(&flags, 0), Some(0));
        assert_eq!(activation_target(&flags, 1), None, "разделитель не активируется");
        assert_eq!(activation_target(&flags, 2), None, "недоступный не активируется ни мышью, ни Invoke");
        assert_eq!(activation_target(&flags, 9), None, "вне диапазона");
    }

    #[test]
    fn key_names_map_to_navigation_and_close_only() {
        assert_eq!(menu_key("down"), Some(MenuKey::Next));
        assert_eq!(menu_key("right"), Some(MenuKey::Next));
        assert_eq!(menu_key("arrowdown"), Some(MenuKey::Next));
        assert_eq!(menu_key("up"), Some(MenuKey::Prev));
        assert_eq!(menu_key("left"), Some(MenuKey::Prev));
        assert_eq!(menu_key("arrowleft"), Some(MenuKey::Prev));
        assert_eq!(menu_key("home"), Some(MenuKey::First));
        assert_eq!(menu_key("end"), Some(MenuKey::Last));
        assert_eq!(menu_key("escape"), Some(MenuKey::Close));
        // Enter/Space — не навигация: их клик синтезирует GPUI, свой
        // обработчик дал бы двойную активацию.
        assert_eq!(menu_key("enter"), None);
        assert_eq!(menu_key("space"), None);
        assert_eq!(menu_key("tab"), None, "Tab обрабатывается по модификаторам в обработчике");
        assert_eq!(menu_key("a"), None);
    }

    #[test]
    fn heights_follow_anvil_ui_components() {
        // Рамка 2 + поля 10 + пункты и разделитель + зазоры 1.
        assert_eq!(menu_height(&[]), 12.0);
        assert_eq!(menu_height(&[item("А")]), 2.0 + 10.0 + MENU_ITEM_H);
        assert_eq!(
            menu_height(&[item("А"), MenuEntry::separator(), item("Б")]),
            2.0 + 10.0 + MENU_ITEM_H + SEPARATOR_H + MENU_ITEM_H + 2.0 * ITEM_GAP
        );
        assert_eq!(MENU_ITEM_H, sizes::CONTROL_H, "пункт — высотой кнопки (STYLE §7)");
        assert_eq!(POPUP_GAP, 4.0, "просвет от кнопки");
        assert_eq!(POPUP_PAD, 5.0, "поля всплывающего");
    }

    #[test]
    fn capped_height_limits_to_visible_rows() {
        let many: Vec<MenuEntry> = (0..14).map(|_| item("Пункт")).collect();
        let rows = 10usize;
        let capped = capped_height(&many, rows);
        // Внутренность: 10 × (30 + 1) − 1, плюс поля и рамка наружу.
        assert_eq!(capped, 2.0 + 2.0 * POPUP_PAD + rows as f32 * (MENU_ITEM_H + ITEM_GAP) - ITEM_GAP);
        assert!(capped < menu_height(&many));
        assert_eq!(capped_height(&many, 0), menu_height(&many), "0 — без ограничения");
        let few = vec![item("А"), item("Б")];
        assert_eq!(capped_height(&few, 10), menu_height(&few), "короткое меню не растягивается");
    }

    #[test]
    fn placement_corners_match_align() {
        // End: правый край по правому (меню действий); Start: левый по левому (select).
        assert_eq!(placement_corners(MenuAlign::End), (Anchor::BottomRight, Anchor::TopRight));
        assert_eq!(placement_corners(MenuAlign::Start), (Anchor::BottomLeft, Anchor::TopLeft));
        // Панель ниже триггера с просветом; переворот вверх — работа anchored.
        assert_eq!(POPUP_GAP, 4.0);
        assert_eq!(WINDOW_EDGE, 4.0);
    }

    #[test]
    fn state_opens_closes_and_keeps_anchor() {
        let mut state = MenuState::new();
        assert!(!state.is_open());
        assert_eq!(state.anchor(), None, "триггер ещё не отрисован");
        state.toggle();
        assert!(state.is_open());
        state.set_open(false);
        assert!(!state.is_open());
        let anchor = bounds(120.0, 40.0, 200.0, 30.0);
        state.capture_anchor(anchor);
        assert_eq!(state.anchor(), Some(anchor));
        state.toggle();
        state.close();
        assert!(!state.is_open());
        assert_eq!(state.anchor(), Some(anchor), "закрытие границы не сбрасывает");
        // Переезд триггера: новый препеинт перезаписывает слот.
        let moved = bounds(120.0, 300.0, 200.0, 30.0);
        state.capture_anchor(moved);
        assert_eq!(state.anchor(), Some(moved));
    }

    #[test]
    fn state_tracks_closing_phase_and_generations() {
        let mut state = MenuState::new();
        assert_eq!(state.generation(), 0);
        assert!(!state.is_visible(), "закрытое меню невидимо и событий не захватывает");
        state.set_open(true);
        assert_eq!(state.generation(), 1, "первое открытие — поколение 1");
        assert!(state.is_open() && state.is_visible() && !state.is_closing());
        state.set_open(true);
        assert_eq!(state.generation(), 1, "повторное открытие того же показа поколение не двигает");
        state.begin_close();
        assert!(!state.is_open() && state.is_closing() && state.is_visible(), "уход: видимо, но не открыто");
        assert_eq!(state.generation(), 2, "уход — своё поколение анимации");
        state.begin_close();
        assert_eq!(state.generation(), 2, "повторный begin_close уход не перезапускает");
        state.finish_close();
        assert!(!state.is_visible());
        // Переоткрытие посреди ухода: уход сброшен, поколение выросло.
        state.set_open(true);
        state.begin_close();
        let during = state.generation();
        state.set_open(true);
        assert!(state.is_open() && !state.is_closing());
        assert_eq!(state.generation(), during + 1);
        // Мгновенное закрытие сбрасывает и уход.
        state.begin_close();
        state.close();
        assert!(!state.is_visible());
        // Ручка прокрутки одна на состояние (клон делит слот).
        let handle = state.scroll_handle();
        handle.scroll_to_item(3);
        assert_eq!(state.scroll_handle().offset(), state.scroll_handle().offset());
    }

    #[test]
    fn animation_keys_never_repeat_between_shows() {
        assert_eq!(animation_key(1, false), 2);
        assert_eq!(animation_key(1, true), 3);
        assert_eq!(animation_key(2, false), 4);
        assert_ne!(animation_key(7, false), animation_key(7, true), "появление и уход делят ключ");
        assert_ne!(animation_key(7, false), animation_key(8, false), "второй показ не наследует анимацию");
        assert_eq!(crate::motion::LEAVE, 0.12, "уход — ступень LEAVE из MOTION.md");
        assert_eq!(crate::motion::STATE, 0.18, "появление — ступень STATE из MOTION.md");
    }

    #[test]
    fn scroll_child_index_counts_gap_spacers() {
        // Колонка: запись, зазор, запись, зазор, … — запись i есть ребёнок 2i.
        assert_eq!(child_index(0), 0);
        assert_eq!(child_index(1), 2);
        assert_eq!(child_index(13), 26);
    }

    #[test]
    fn row_colors_match_menu_row() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            let plain = MenuItem::new("Открыть");
            let style = row_style(&p, &plain, false);
            assert_eq!(style.fg, p.text, "dark {dark}");
            assert_eq!(style.icon_fg, p.weak, "значок в покое — weak");
            assert_eq!(style.hover_fill, Some(p.popup_hover));
            assert_eq!(row_style(&p, &plain, true).icon_fg, p.text, "под курсором значок светлеет");

            let danger = MenuItem::new("Удалить").danger(true);
            let danger_style = row_style(&p, &danger, true);
            assert_eq!(danger_style.fg, p.danger, "dark {dark}");
            assert_eq!(danger_style.hover_fill, Some(p.badge_fill(p.danger)));

            let disabled = MenuItem::new("Выпуск").danger(true).disabled(true);
            let disabled_style = row_style(&p, &disabled, true);
            assert_eq!(disabled_style.fg, p.faint, "недоступный опасный — тоже faint, как menu_row");
            assert_eq!(disabled_style.hover_fill, None);
        }
    }

    #[test]
    fn items_carry_mandatory_name_checked_and_slot() {
        let action = MenuItem::new("Открыть проект").label("Открыть");
        assert_eq!(&**action.name(), "Открыть проект", "имя — аргумент, не вывод из подписи");
        assert_eq!(&**action.label_text(), "Открыть");
        assert!(action.is_enabled());
        assert_eq!(action.checked, None);

        let chosen = MenuItem::check("Светлая", true);
        assert_eq!(chosen.checked, Some(true));
        let unchosen = MenuItem::check("Тёмная", false);
        assert_eq!(unchosen.checked, Some(false));

        // Слот значка нужен, если значок есть хоть у одного или пункт — выбор.
        assert!(!slotted(&[MenuEntry::item(action.clone())]));
        assert!(slotted(&[MenuEntry::item(action.clone().icon(Icon::Gear))]));
        assert!(slotted(&[MenuEntry::item(unchosen)]));
        assert!(!slotted(&[MenuEntry::separator()]));
    }

    #[test]
    fn constructor_defaults_and_validation() {
        let p = Palette::new(false, Accent::default());
        let menu = Menu::new(p, "gear-menu", "Настройки", vec![item("Обновить")]);
        assert!(!menu.open);
        assert!(!menu.closing);
        assert_eq!(menu.generation, 0);
        assert!(menu.scroll_handle.is_none());
        assert_eq!(menu.anchor_bounds, None);
        assert_eq!(menu.align, MenuAlign::End, "меню действий — правым краем");
        assert_eq!(menu.max_visible_rows, 0);
        let select_ready = menu.align(MenuAlign::Start).max_visible_rows(10).open(true);
        assert_eq!(select_ready.align, MenuAlign::Start, "select: левым краем и 10 строк");
        assert!(select_ready.open);
    }
}
