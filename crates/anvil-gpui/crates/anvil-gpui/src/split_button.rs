//! Раздельная кнопка: слева основное действие, справа стрелка, раскрывающая
//! [`Menu`](crate::menu::Menu) вызывающего, у каждой части свой фокус и своя
//! остановка Tab. Одна пилюля высотой 30; меню действий выравнивается правым
//! краем по правому краю пилюли ([`MenuAlign::End`](crate::menu::MenuAlign::End)):
//! границы триггера для меню — вся пилюля, поэтому правый край стрелки и
//! правый край пилюли совпадают.
//!
//! Числа и цвета — те же, что у `split_button` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md`: высота 30
//! ([`sizes::CONTROL_H`]), радиус 6 ([`sizes::RADIUS_CONTROL`]) по внешним
//! углам каждой зоны, отступы по бокам 12, зона стрелки 28, значок 16
//! ([`sizes::ICON_IN_CONTROL`]), зазор после значка в основной части 7,
//! разделитель 1 между зонами. Цвета зон в покое, под курсором и под нажатием —
//! те же четыре вида [`Kind`], что у [`Button`](crate::buttons::Button)
//! (таблица `resolve` в `buttons.rs`): главная — акцент с полужирной подписью,
//! обычная — `raised`/`border`/`text`, тихая — без фона, опасная —
//! `badge_fill(danger)`. Разделитель — как в `anvil-ui`: у главной
//! `on_accent` × 0.3, у остальных и у отключённой — `border`. Отключённая —
//! плоская (`raised`/`border`/`faint`, у тихой фон прозрачный), как кнопка.
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1: имена
//! обеих частей и имя меню — обязательные аргументы конструкторов и
//! локализуются вызывающим (`tr(lang, "Запустить")` возвращает `&'static str`);
//! подпись основной части по умолчанию совпадает с её именем, но задаётся
//! отдельно ([`.label(...)`](SplitButton::label)) и никогда в имя не выводится.
//! Подсказка стрелки по умолчанию — её имя (в `anvil-ui` у части меню имя и
//! подсказка — один `menu_hint`); переопределяется
//! [`.arrow_tooltip(...)`](SplitButton::arrow_tooltip). Роль кнопки, имя,
//! фокус и остановку Tab ставит конструктор каждой зоне по отдельности:
//! остановка Tab у пилюли две (основная часть, затем стрелка — порядок обхода
//! задаёт порядок ручек в дереве), а у открытого меню остановки нет — она
//! остаётся на стрелке-триггере, как у самого [`Menu`](crate::menu::Menu).
//! На стрелке стоит `aria_expanded` по снимку открытого состояния меню
//! ([`.menu_state(...)`](SplitButton::menu_state)).
//!
//! Палитру, обе ручки фокуса с остановкой Tab и состояние меню передаёт
//! вызывающий каждый кадр, как у кнопок: палитра — обязательный аргумент
//! конструктора, ручки живут в состоянии вида ([`crate::a11y::tab_stop_handle`]),
//! набор новые на каждый кадр не создаёт. Включённая пилюля без любой из ручек —
//! ошибка в отладочной сборке (`debug_assert` в `render`).
//!
//! Независимость частей: основное действие и раскрытие меню — разные
//! обработчики ([`.on_primary(...)`](SplitButton::on_primary) и
//! [`.on_toggle_menu(...)`](SplitButton::on_toggle_menu)), и каждая часть
//! активируется только со своим. Активация основной части — клик мыши,
//! Enter/Space и Invoke одним ядром, как у кнопки: собственного обработчика
//! клавиш у неё нет, потому что клик на отпускании Enter/Space синтезирует
//! сам GPUI, — иначе одно нажатие срабатывало бы дважды. У стрелки
//! Enter/Space и Invoke приходят тем же синтезированным кликом, а не своим
//! обработчиком; свой обработчик клавиш у стрелки решает только открытие со
//! стрелок и закрытие из меню (см. ниже) и активацию не дублирует: Enter/Space
//! в его таблицу не входят вовсе.
//!
//! Клавиатура стрелки (`on_key_down`, только включённая часть с обработчиком
//! раскрытия): ↓ — [`SplitActivation::OpenFirst`], ↑ —
//! [`SplitActivation::OpenLast`] (открыть меню и сфокусировать первый/последний
//! доступный пункт; если меню уже открыто мышью и фокус на стрелке — только
//! сфокусировать край, решает обработчик по состоянию), Escape при открытом
//! меню — [`SplitActivation::Close`] без остановки распространения, Tab при
//! открытом меню — тот же `Close`, но с `cx.stop_propagation()`, чтобы общий
//! цикл Tab в этот же такт фокус дальше не унёс. При закрытом меню Escape и
//! Tab стрелка не перехватывает: Tab идёт по обычному циклу приложения.
//! Мышь и Enter/Space на стрелке обработчик получает как
//! [`SplitActivation::Mouse`] / [`SplitActivation::Keyboard`] — вызывающий
//! сам решает, что значит нажатие при открытом меню (обычно начать уход и
//! вернуть фокус стрелке), и где фокус после открытия с клавиатуры (крайний
//! пункт — [`focus_edge_item_scrolled`](crate::menu::focus_edge_item_scrolled)
//! с ручкой [`MenuState::scroll_handle`](crate::menu::MenuState::scroll_handle),
//! чтобы сфокусированный пункт прокручиваемого меню оказался виден): набор
//! состояние приложения не хранит, состояние меню —
//! [`MenuState`](crate::menu::MenuState) в виде вызывающего.
//!
//! Отключение ([`.disabled(true)`](SplitButton::disabled)): обе части плоские,
//! без фокуса, без остановок Tab, без курсора-руки и без обработчиков — мышь,
//! клавиши и Invoke не срабатывает ни одна часть; узлы с ролями и именами в
//! дереве остаются. Границы пилюли для меню продолжает снимать захват из
//! [`.menu_state(...)`](SplitButton::menu_state), а `aria_expanded` показывает
//! снимок как есть: вызывающий, отключивший пилюлю при открытом меню, закрывает
//! меню сам.
//!
//! Движение: у самой пилюли анимации нет (подложки hover/pressed — стили GPUI,
//! как у кнопок); появление панели меню — ступень
//! [`crate::motion::STATE`] внутри [`Menu`](crate::menu::Menu). Уход — фаза
//! закрытия по [`crate::motion::LEAVE`] из обновлённого `menu.rs`
//! ([`MenuState::begin_close`](crate::menu::MenuState::begin_close) →
//! [`Menu::closing`](crate::menu::Menu::closing)): панель ещё рисуется
//! прозрачнеющей, но обработчиков и фокуса у неё уже нет. Таймером конца
//! ухода владеет вызывающий — точная схема с `generation` и быстрым
//! переоткрытием в сниппете ниже, шаг за шагом; при «меньше движения»
//! завершение — сразу, без таймера.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod menu;
//! pub mod split_button;
//! pub use menu::{Menu, MenuAlign, MenuEntry, MenuItem, MenuScrim, MenuState, focus_edge_item_scrolled, menu_width};
//! pub use split_button::{SplitActivation, SplitButton};
//!
//! // в состоянии вида программы:
//! //   split_menu: MenuState = MenuState::new(),
//! //   focus_split_main: FocusHandle = tab_stop_handle(cx),
//! //   focus_split_arrow: FocusHandle = tab_stop_handle(cx),
//! //   split_entries: Vec<MenuEntry> = ...,
//! //   focus_split_items: Vec<FocusHandle> = entries.iter().map(|_| cx.focus_handle()).collect(),
//! //   focus_split_container: FocusHandle = cx.focus_handle(),
//! // заданный один раз при старте: split_menu.bind_trigger_focus(focus_split_arrow.clone())
//!
//! // отрисовка (корень — относительный на всё окно, как в шапке menu.rs):
//! div().relative().size_full()
//!     .child(
//!         SplitButton::primary(palette, "run-split", tr(lang, "Запустить"), tr(lang, "Другие профили…"))
//!             .label(tr(lang, "Запустить · test"))
//!             .icon(Some(Icon::Play))
//!             .focus_main(self.focus_split_main.clone())
//!             .focus_arrow(self.focus_split_arrow.clone())
//!             .menu_state(&self.split_menu)
//!             .on_primary(cx, |this, _window, cx| this.run_current(cx))
//!             .on_toggle_menu(cx, |this, activation, window, cx| this.split_toggled(activation, window, cx))
//!     )
//!     .when(self.split_menu.is_visible(), |root| root
//!         .child(MenuScrim::new("run-split-scrim")
//!             .on_dismiss(cx, |this, window, cx| this.split_begin_close(window, cx)))
//!         .child(Menu::new(palette, "run-split-menu", tr(lang, "Другие профили…"), self.split_entries.clone())
//!             .open(self.split_menu.is_open())
//!             .closing(self.split_menu.is_closing())
//!             .generation(self.split_menu.generation())
//!             .anchor_bounds(self.split_menu.anchor())
//!             .align(MenuAlign::End)
//!             .width(menu_width(window, 240.0, &self.split_entries))
//!             .scroll_handle(self.split_menu.scroll_handle())
//!             .focus_handles(self.focus_split_items.clone())
//!             .container_focus(self.focus_split_container.clone())
//!             .trigger_focus(self.focus_split_arrow.clone())
//!             .on_activate(cx, |this, index, window, cx| this.split_chosen(index, window, cx))
//!             .on_close(cx, |this, _window, cx| this.split_close_from_inside(cx))))
//!
//! // обработчик стрелки в виде вызывающего (логика — его, набор только зовёт):
//! //   fn split_toggled(&mut self, activation: SplitActivation, window: &mut Window, cx: &mut Context<Self>) {
//! //       match activation {
//! //           SplitActivation::Close => self.split_begin_close(window, cx),
//! //           SplitActivation::OpenFirst => { self.split_menu.set_open(true); focus_edge_item_scrolled(&self.split_entries, &self.focus_split_items, Some(&self.split_menu.scroll_handle()), true, window, cx); }
//! //           SplitActivation::OpenLast => { self.split_menu.set_open(true); focus_edge_item_scrolled(&self.split_entries, &self.focus_split_items, Some(&self.split_menu.scroll_handle()), false, window, cx); }
//! //           SplitActivation::Mouse => if self.split_menu.is_open() { self.split_begin_close(window, cx) } else { self.split_menu.set_open(true); },
//! //           SplitActivation::Keyboard => if self.split_menu.is_open() { self.split_begin_close(window, cx) } else { self.split_menu.set_open(true); focus_edge_item_scrolled(&self.split_entries, &self.focus_split_items, Some(&self.split_menu.scroll_handle()), true, window, cx); },
//! //       }
//! //       cx.notify();
//! //   }
//!
//! // Таймер конца ухода — у вызывающего, ровно по этой схеме (как в примере menus.rs):
//! //   fn split_begin_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
//! //       self.split_menu.begin_close();          // фаза ухода: панель без обработчиков ещё LEAVE мс
//! //       self.split_menu.return_focus(window, cx);
//! //       self.split_schedule_finish(cx);
//! //       cx.notify();
//! //   }
//! //   fn split_close_from_inside(&mut self, cx: &mut Context<Self>) {   // Escape/Tab изнутри Menu: фокус триггеру уже вернул сам Menu
//! //       self.split_menu.begin_close();
//! //       self.split_schedule_finish(cx);
//! //   }
//! //   fn split_schedule_finish(&mut self, cx: &mut Context<Self>) {
//! //       if Motion::reduced(cx) { self.split_menu.finish_close(); return; }   // «меньше движения»: уход мгновенный, таймера нет
//! //       let generation = self.split_menu.generation();
//! //       let delay = motion::duration(motion::LEAVE);
//! //       cx.spawn(|this, cx| async move {
//! //           cx.background_executor().timer(delay).await;
//! //           let _ = this.update(cx, |this, cx| {
//! //               if this.split_menu.generation() == generation { this.split_menu.finish_close(); }
//! //               cx.notify();
//! //           });
//! //       }).detach();
//! //   }
//! // Быстрое переоткрытие: set_open(true) посреди ухода — новое поколение и
//! // сброс closing; таймер прошлого ухода при срабатывании видит чужое
//! // поколение и finish_close не зовёт. Переоткрыли и успели закрыть снова
//! // до его срабатывания: begin_close поднял поколение ещё раз и завёл
//! // второй таймер; первый (стартовал раньше) срабатывает первым, видит
//! // несовпадение и молчит, второй завершает актуальный уход.
//! ```
//!
//! Границы триггера для меню снимает сама пилюля: [`.menu_state(...)`](SplitButton::menu_state)
//! ставит [`MenuState::capture`](crate::menu::MenuState::capture) на обёртку
//! вокруг пилюли, поэтому оборачивать триггер вызывающему не нужно. Пока
//! `menu_state` не передан, `aria_expanded` всегда `false`, а клавиши стрелки
//! трактуются как при закрытом меню.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnyView, App, Bounds, ClickEvent, Context, ElementId, FocusHandle, Pixels, Rgba, Role,
    SharedString, Window, div,
};

use crate::a11y::button_semantics;
use crate::icons::Icon;
use crate::menu::MenuState;
use crate::palette::Palette;
use crate::sizes;
use crate::types::Kind;
use crate::typography::{BODY, Role as TextRole};

/// Боковой отступ основной части, px (как `pad = 12.0` у кнопок и `split_button`).
const PAD_X: f32 = 12.0;
/// Ширина зоны стрелки, px (28 в `split_button` у `anvil-ui`).
pub const ARROW_W: f32 = 28.0;
/// Зазор между значком и подписью в основной части, px (7 в `anvil-ui`, только со значком).
const ICON_GAP: f32 = 7.0;
/// Суффикс `id` основной части от базового `id` пилюли.
const MAIN_SUFFIX: usize = 0;
/// Суффикс `id` зоны стрелки от базового `id` пилюли.
const ARROW_SUFFIX: usize = 1;

/// Чем вызвана активация стрелки: обработчик раскрытия вызывающего по этому
/// значению решает, открывать ли меню, закрывать ли и куда ставить фокус.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitActivation {
    /// Щелчок мышью (или тапом) по стрелке.
    Mouse,
    /// Enter/Space на сфокусированной стрелке и Invoke из дерева доступности.
    Keyboard,
    /// Клавиша ↓ на стрелке: открыть меню и сфокусировать первый доступный
    /// пункт; если меню уже открыто — только сфокусировать первый пункт.
    OpenFirst,
    /// Клавиша ↑ на стрелке: то же к последнему доступному пункту.
    OpenLast,
    /// Escape или Tab на стрелке при открытом меню: начать уход меню и
    /// вернуть фокус стрелке (Tab при этом не уходит в общий цикл).
    Close,
}

/// Единое ядро основного действия: обработчик вызывающего, доведённый до
/// сигнатуры с событием клика, как у [`Button`](crate::buttons::Button).
/// Мышь и Enter/Space приходят одним путём: GPUI 0.3 на фокусированном
/// элементе синтезирует `ClickEvent::Keyboard` при отпускании Enter/Space,
/// поэтому собственного обработчика клавиш здесь нет — иначе одно нажатие
/// срабатывало бы дважды. Invoke зовёт то же ядро напрямую.
type PrimaryCore = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Ядро раскрытия меню: получает [`SplitActivation`].
type ArrowCore = Rc<dyn Fn(SplitActivation, &mut Window, &mut App)>;

/// Слушатель захвата границ триггера из [`MenuState::capture`], завёрнутый
/// до типа со `'static`-временем жизни (сам захват уже `'static`-копия `Rc`).
type CaptureCore = Rc<dyn Fn(Vec<Bounds<Pixels>>, &mut Window, &mut App)>;

/// `id` основной части пилюли: базовый `id` с суффиксом [`MAIN_SUFFIX`].
fn main_id(id: &'static str) -> ElementId {
    ElementId::named_usize(id, MAIN_SUFFIX)
}

/// `id` зоны стрелки: базовый `id` с суффиксом [`ARROW_SUFFIX`].
fn arrow_id(id: &'static str) -> ElementId {
    ElementId::named_usize(id, ARROW_SUFFIX)
}

/// Сработает ли основная часть: включена и обработчик поставлен. Один
/// предикат на все каналы (мышь, синтезированный клик клавиатуры, Invoke) —
/// отключённая пилюля не слушает ни один канал ни одной части.
fn main_fires(enabled: bool, has_handler: bool) -> bool {
    enabled && has_handler
}

/// Сработает ли стрелка: включена и обработчик раскрытия поставлен.
/// Не зависит от основного действия — части независимы.
fn arrow_fires(enabled: bool, has_handler: bool) -> bool {
    enabled && has_handler
}

/// Канал клика стрелки в [`SplitActivation`]: мышь и тап — `Mouse`,
/// синтезированная клавиатура GPUI — `Keyboard`.
fn activation_from_click(event: &ClickEvent) -> SplitActivation {
    match event {
        ClickEvent::Keyboard(_) => SplitActivation::Keyboard,
        ClickEvent::Mouse(_) | ClickEvent::Touch(_) => SplitActivation::Mouse,
    }
}

/// Куда ведёт клавиша на стрелке. Enter/Space сюда нет сознательно: их клик
/// синтезирует сам GPUI на сфокусированной стрелке — свой путь дал бы
/// двойную активацию. Возвращается пара (активация, остановить ли
/// распространение); Tab при закрытом меню и Escape при закрытом меню
/// стрелкой не перехватываются (`None`): Tab идёт обычным циклом приложения.
fn arrow_key_action(key: &str, menu_open: bool) -> Option<(SplitActivation, bool)> {
    match key {
        "down" | "arrowdown" => Some((SplitActivation::OpenFirst, false)),
        "up" | "arrowup" => Some((SplitActivation::OpenLast, false)),
        "escape" if menu_open => Some((SplitActivation::Close, false)),
        "tab" if menu_open => Some((SplitActivation::Close, true)),
        _ => None,
    }
}

/// Раздельная кнопка. Собирается конструктором вида, подпись, значок, ручки
/// фокуса и обработчики ставятся цепочкой; рендер — через [`RenderOnce`],
/// как принято в GPUI 0.3. Меню вызывающий рисует сам ([`Menu`](crate::menu::Menu)
/// у корня окна, см. шапку модуля): пилюля только раскрывает его обработчиком
/// стрелки и отдаёт снимок состояния для `aria_expanded` и клавиш.
#[derive(gpui::IntoElement)]
pub struct SplitButton {
    kind: Kind,
    palette: Palette,
    id: &'static str,
    name: SharedString,
    menu_name: SharedString,
    label: SharedString,
    icon: Option<Icon>,
    arrow_hint: Option<SharedString>,
    disabled: bool,
    focus_main: Option<FocusHandle>,
    focus_arrow: Option<FocusHandle>,
    min_w: Option<f32>,
    primary: Option<PrimaryCore>,
    toggle: Option<ArrowCore>,
    menu_open: bool,
    menu_capture: Option<CaptureCore>,
}

impl SplitButton {
    /// Пилюля вида `kind`: базовый `id` и имена обеих частей для диктора —
    /// обязательны. `name` — основное действие («Запустить»), `menu_name` —
    /// стрелка («Другие профили…»); локализуются вызывающим (`tr(lang, …)`).
    /// Подпись основной части по умолчанию совпадает с `name`.
    pub fn new(
        kind: Kind,
        palette: Palette,
        id: &'static str,
        name: &'static str,
        menu_name: &'static str,
    ) -> SplitButton {
        debug_assert!(!name.is_empty(), "основная часть раздельной кнопки без имени для диктора: {id}");
        debug_assert!(!menu_name.is_empty(), "стрелка раздельной кнопки без имени для диктора: {id}");
        SplitButton {
            kind,
            palette,
            id,
            name: SharedString::from(name),
            menu_name: SharedString::from(menu_name),
            label: SharedString::from(name),
            icon: None,
            arrow_hint: None,
            disabled: false,
            focus_main: None,
            focus_arrow: None,
            min_w: None,
            primary: None,
            toggle: None,
            menu_open: false,
            menu_capture: None,
        }
    }

    /// Главная пилюля экрана (одна на экран), заливка акцентом, полужирная подпись.
    pub fn primary(palette: Palette, id: &'static str, name: &'static str, menu_name: &'static str) -> SplitButton {
        SplitButton::new(Kind::Primary, palette, id, name, menu_name)
    }

    /// Обычная пилюля: поверхность с рамкой.
    pub fn secondary(palette: Palette, id: &'static str, name: &'static str, menu_name: &'static str) -> SplitButton {
        SplitButton::new(Kind::Secondary, palette, id, name, menu_name)
    }

    /// Тихая пилюля: без фона до наведения, текст `weak`.
    pub fn ghost(palette: Palette, id: &'static str, name: &'static str, menu_name: &'static str) -> SplitButton {
        SplitButton::new(Kind::Ghost, palette, id, name, menu_name)
    }

    /// Пилюля необратимого действия; всегда ведёт к подтверждению (правило вида).
    pub fn danger(palette: Palette, id: &'static str, name: &'static str, menu_name: &'static str) -> SplitButton {
        SplitButton::new(Kind::Danger, palette, id, name, menu_name)
    }

    /// Подпись основной части на экране. Имя для диктора остаётся аргументом
    /// конструктора и из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> SplitButton {
        self.label = label.into();
        self
    }

    /// Значок (16 px) перед подписью основной части, как `icon` в `anvil-ui`;
    /// `None` (по умолчанию) — без значка и без зазора после него.
    pub fn icon(mut self, icon: Option<Icon>) -> SplitButton {
        self.icon = icon;
        self
    }

    /// Подсказка стрелки при наведении. Без вызова подсказкой служит имя
    /// стрелки (как `menu_hint` в `anvil-ui` — он же имя для диктора).
    pub fn arrow_tooltip(mut self, hint: impl Into<SharedString>) -> SplitButton {
        self.arrow_hint = Some(hint.into());
        self
    }

    /// Текст подсказки стрелки сейчас: переопределение или её имя.
    fn arrow_hint_text(&self) -> SharedString {
        self.arrow_hint.clone().unwrap_or_else(|| self.menu_name.clone())
    }

    /// Отключённая пилюля: обе части плоские и тихие (`faint`), без фокуса,
    /// без остановок Tab, без курсора-руки и без обработчиков — мышь, клавиши
    /// и Invoke не активируют ни одну часть. Узлы с ролями и именами в дереве
    /// остаются.
    pub fn disabled(mut self, disabled: bool) -> SplitButton {
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса основной части с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]). Необязательна только у отключённой пилюли.
    pub fn focus_main(mut self, focus: FocusHandle) -> SplitButton {
        self.focus_main = Some(focus);
        self
    }

    /// Ручка фокуса стрелки с остановкой Tab из состояния вида — вторая,
    /// отдельная остановка пилюли. Эту же ручку вызывающий привязывает
    /// триггером меню (`MenuState::bind_trigger_focus`), чтобы закрытие меню
    /// возвращало фокус на стрелку.
    pub fn focus_arrow(mut self, focus: FocusHandle) -> SplitButton {
        self.focus_arrow = Some(focus);
        self
    }

    /// Наименьшая ширина пилюли, px: в GPUI 0.3 нет `min-width`, значение
    /// применяется как ширина пилюли, как у кнопки.
    pub fn min_width(mut self, px: f32) -> SplitButton {
        self.min_w = Some(px);
        self
    }

    /// Снимок состояния меню вызывающего на этот кадр: открыто ли меню
    /// (для `aria_expanded` стрелки и клавиш ↓/↑/Escape/Tab; в фазе ухода
    /// `LEAVE` снимок уже «закрыто» — `aria_expanded` false, пока панель
    /// прозрачнеет) и захват границ
    /// пилюли для меню — [`MenuState::capture`](crate::menu::MenuState::capture)
    /// ставится на обёртку вокруг пилюли, поэтому оборачивать триггер
    /// вызывающему не нужно. Звать каждый кадр отрисовки, как палитру.
    pub fn menu_state(mut self, state: &MenuState) -> SplitButton {
        self.menu_open = state.is_open();
        let capture = state.capture();
        self.menu_capture = Some(Rc::new(move |bounds: Vec<Bounds<Pixels>>, window: &mut Window, cx: &mut App| {
            capture(bounds, window, cx)
        }));
        self
    }

    /// Открыто ли меню сейчас — явный снимок без [`MenuState`], для вызывающих,
    /// держащих открытость своим флагом (захват границ тогда остаётся на них).
    /// `.menu_state(...)` после этого вызова снимок перезаписывает.
    pub fn menu_open(mut self, open: bool) -> SplitButton {
        self.menu_open = open;
        self
    }

    /// Обработчик основного действия: его зовут клик мыши, Enter/Space на
    /// сфокусированной основной части и Invoke из дерева доступности — ровно
    /// один раз на нажатие. Обработчик ставится на вид вызывающего через
    /// `cx.listener` (обёртку над слабой ссылкой на вид), поэтому вид в ядро
    /// напрямую не попадает (`docs/GPUI-KIT.md` §3.2); событие ввода ему не
    /// передаётся — «мышиное» и «клавиатурное» нажатия одинаковы.
    pub fn on_primary<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> SplitButton
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let core = cx.listener(move |view, _event, window, cx| {
            handler.borrow_mut()(view, window, cx);
        });
        self.primary = Some(Rc::new(core));
        self
    }

    /// Обработчик стрелки: его зовут клик мыши, Enter/Space, Invoke и клавиши
    /// ↓/↑/Escape/Tab при открытом меню — с пояснением
    /// [`SplitActivation`], чем вызвана активация. Ровно один раз на нажатие:
    /// Enter/Space приходят синтезированным кликом GPUI, своего обработчика
    /// у них здесь нет. Открывает/закрывает меню и ставит фокус обработчик
    /// вызывающего — состояние меню живёт в его виде (см. шапку модуля).
    pub fn on_toggle_menu<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, SplitActivation, &mut Window, &mut Context<V>) + 'static,
    ) -> SplitButton
    where
        V: 'static,
    {
        self.toggle = Some(arrow_core(cx, handler));
        self
    }
}

/// Обёртка над слабой ссылкой на вид вызывающего для ядра стрелки
/// (`docs/GPUI-KIT.md` §3.2; тот же приём, что `activate_core` в `menu.rs`).
fn arrow_core<V>(
    cx: &Context<V>,
    handler: impl FnMut(&mut V, SplitActivation, &mut Window, &mut Context<V>) + 'static,
) -> ArrowCore
where
    V: 'static,
{
    let handler = Rc::new(RefCell::new(handler));
    let view = cx.entity().downgrade();
    Rc::new(move |activation, window, cx| {
        let handler = Rc::clone(&handler);
        let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, activation, window, cx));
    })
}

/// Состояние зоны пилюли для разрешения цветов. Нажатие сильнее наведения:
/// пока указатель удерживается над зоной, она нажата, а не «под курсором» —
/// как `pressed` в `anvil-ui` и у кнопок набора.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Hover,
    Pressed,
}

/// Цвета одного состояния зоны. `fill = None` — прозрачный фон (тихая пилюля),
/// `border = None` — прозрачная рамка.
#[derive(Debug, Clone, Copy, PartialEq)]
struct KindStyle {
    fill: Option<Rgba>,
    border: Option<Rgba>,
    fg: Rgba,
    semibold: bool,
}

/// Умножить цветные каналы на долю, прозрачность не трогая
/// (`gamma_multiply` в `anvil-ui`, для нажатой главной, рамки Danger и разделителя).
fn dim(color: Rgba, factor: f32) -> Rgba {
    Rgba { r: color.r * factor, g: color.g * factor, b: color.b * factor, a: color.a }
}

/// Плавное смешение к другому цвету (`lerp_to_gamma` у акцента под курсором).
fn lerp(color: Rgba, to: Rgba, t: f32) -> Rgba {
    Rgba {
        r: color.r + (to.r - color.r) * t,
        g: color.g + (to.g - color.g) * t,
        b: color.b + (to.b - color.b) * t,
        a: color.a + (to.a - color.a) * t,
    }
}

/// Прозрачный цвет: пилюли без фона и без рамки.
const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// Непрозрачный белый и чёрный для наведения главной пилюли.
const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

/// Цвета вида в состоянии — та же таблица, что `resolve` у кнопок набора
/// (`buttons.rs`): каждый вид пилюли выглядит как кнопка того же вида.
/// Отключённая — одна на все виды: плоская, с тихим текстом; у тихой фон
/// остаётся прозрачным.
fn resolve(kind: Kind, p: &Palette, state: State, enabled: bool) -> KindStyle {
    let semibold = kind == Kind::Primary;
    if !enabled {
        return match kind {
            Kind::Ghost => KindStyle { fill: None, border: None, fg: p.faint, semibold },
            _ => KindStyle { fill: Some(p.raised), border: Some(p.border), fg: p.faint, semibold },
        };
    }
    match kind {
        Kind::Primary => {
            let fill = match state {
                State::Pressed => dim(p.accent, 0.85),
                State::Hover => lerp(p.accent, if p.dark { WHITE } else { BLACK }, 0.08),
                State::Normal => p.accent,
            };
            KindStyle { fill: Some(fill), border: None, fg: p.on_accent, semibold }
        }
        Kind::Secondary => {
            let (fill, border) = match state {
                State::Pressed => (p.border, p.border_strong),
                State::Hover => (p.hover, p.border_strong),
                State::Normal => (p.raised, p.border),
            };
            KindStyle { fill: Some(fill), border: Some(border), fg: p.text, semibold }
        }
        Kind::Ghost => {
            let (fill, fg) = match state {
                State::Pressed => (Some(p.border), p.text),
                State::Hover => (Some(p.hover), p.text),
                State::Normal => (None, p.weak),
            };
            KindStyle { fill, border: None, fg, semibold }
        }
        Kind::Danger => {
            // Заливка непрозрачная и под курсором не меняется — меняется рамка:
            // иначе красный текст теряет контраст в светлой теме.
            let border = match state {
                State::Normal => dim(p.danger, 0.5),
                State::Hover | State::Pressed => p.danger,
            };
            KindStyle { fill: Some(p.badge_fill(p.danger)), border: Some(border), fg: p.danger, semibold }
        }
    }
}

/// Цвет разделителя между зонами, как в `split_button` у `anvil-ui`: у главной
/// приглушённый `on_accent` (× 0.3), у остальных видов и у отключённой — `border`.
fn divider_color(kind: Kind, p: &Palette, enabled: bool) -> Rgba {
    if enabled && kind == Kind::Primary { dim(p.on_accent, 0.3) } else { p.border }
}

/// Цвет GPUI из канала палитры (как `col` у кнопок).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Подсказка стрелки: имя-подсказка по умолчанию — её же имя для диктора
/// (как `on_hover_text(menu_hint)` в `anvil-ui`). Вид маленький и глупый:
/// всплывающий слой (`popup` + `border_strong`, радиус карточки), палитру
/// несёт с собой, — тот же приём, что подсказка кнопки-значка.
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
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .px(sizes::px(sizes::GAP_X))
            .py(sizes::px(sizes::GAP_Y))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .text_color(col(self.palette.text))
            .child(self.text.clone())
    }
}

impl RenderOnce for SplitButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.disabled || (self.focus_main.is_some() && self.focus_arrow.is_some()),
            "пилюля {} без ручек фокуса: фокус хранится в состоянии вида, передайте \
             .focus_main(tab_stop_handle(cx)) и .focus_arrow(tab_stop_handle(cx))",
            self.id
        );
        debug_assert!(!self.name.is_empty(), "основная часть раздельной кнопки {} без имени", self.id);
        debug_assert!(!self.menu_name.is_empty(), "стрелка раздельной кнопки {} без имени", self.id);

        let palette = self.palette;
        let enabled = !self.disabled;
        let base = resolve(self.kind, &palette, State::Normal, enabled);
        let role: TextRole = if base.semibold { TextRole::semibold(BODY.size) } else { BODY };
        let hovered = resolve(self.kind, &palette, State::Hover, true);
        let pressed = resolve(self.kind, &palette, State::Pressed, true);

        // Основная часть: действие. Своих клавишных обработчиков нет —
        // Enter/Space синтезирует тот же клик сам GPUI, Invoke зовёт ядро.
        let mut main_zone = div().id(main_id(self.id));
        main_zone = match (&self.focus_main, enabled) {
            (Some(focus), true) => button_semantics(main_zone, &self.name, focus),
            // Отключённая (или без ручки в релизе): роль и имя остаются,
            // фокуса и остановки Tab нет — в цикл часть не попадает.
            _ => main_zone.role(Role::Button).aria_label(self.name.clone()),
        };
        main_zone = main_zone
            .h_full()
            .flex_1()
            .flex()
            .flex_row()
            .items_center()
            .px(sizes::px(PAD_X))
            .rounded_l(sizes::px(sizes::RADIUS_CONTROL))
            .font(role.font())
            .text_size(role.size_px())
            .text_color(col(base.fg));
        if let Some(icon) = self.icon {
            main_zone = main_zone
                .child(icon.element(sizes::px(sizes::ICON_IN_CONTROL), col(base.fg)))
                .child(div().flex_none().w(sizes::px(ICON_GAP)));
        }
        main_zone = main_zone.child(self.label.clone());
        if let Some(fill) = base.fill {
            main_zone = main_zone.bg(col(fill));
        }
        if enabled {
            main_zone = main_zone
                .cursor_pointer()
                .hover(move |style| {
                    let style = match hovered.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(hovered.border.unwrap_or(TRANSPARENT))).text_color(col(hovered.fg))
                })
                .active(move |style| {
                    let style = match pressed.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(pressed.border.unwrap_or(TRANSPARENT))).text_color(col(pressed.fg))
                })
                .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
        }
        if main_fires(enabled, self.primary.is_some()) {
            // `main_fires` гарантирует обработчик; все три канала зовут одно ядро.
            let handler = self.primary.clone().expect("main_fires без обработчика не срабатывает");
            let on_click = Rc::clone(&handler);
            main_zone = main_zone.on_click(move |event, window, cx| on_click(event, window, cx));
            main_zone = main_zone.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                handler(&ClickEvent::default(), window, cx);
            });
        }

        // Стрелка: раскрытие меню вызывающего. Enter/Space и Invoke приходят
        // синтезированным кликом/Invoke в то же ядро `toggle`; клавиши
        // ↓/↑/Escape/Tab решает `arrow_key_action` — Enter/Space туда не
        // входят, двойной активации быть не может.
        let mut arrow_zone = div().id(arrow_id(self.id));
        arrow_zone = match (&self.focus_arrow, enabled) {
            (Some(focus), true) => button_semantics(arrow_zone, &self.menu_name, focus),
            _ => arrow_zone.role(Role::Button).aria_label(self.menu_name.clone()),
        };
        arrow_zone = arrow_zone
            .aria_expanded(self.menu_open)
            .h_full()
            .flex_none()
            .w(sizes::px(ARROW_W))
            .flex()
            .items_center()
            .justify_center()
            .rounded_r(sizes::px(sizes::RADIUS_CONTROL))
            .text_color(col(base.fg))
            .child(Icon::ArrowDown.element(sizes::px(sizes::ICON_IN_CONTROL), col(base.fg)));
        if let Some(fill) = base.fill {
            arrow_zone = arrow_zone.bg(col(fill));
        }
        if enabled {
            arrow_zone = arrow_zone
                .cursor_pointer()
                .hover(move |style| {
                    let style = match hovered.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(hovered.border.unwrap_or(TRANSPARENT))).text_color(col(hovered.fg))
                })
                .active(move |style| {
                    let style = match pressed.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(pressed.border.unwrap_or(TRANSPARENT))).text_color(col(pressed.fg))
                })
                .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
        }
        // Подсказка — всегда (имя стрелки — её текст по умолчанию): у
        // отключённой подсказка объясняет действие не хуже включённой.
        let hint = self.arrow_hint_text();
        arrow_zone = arrow_zone
            .tooltip(move |_window, cx| AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette })));
        if arrow_fires(enabled, self.toggle.is_some()) {
            let toggle = self.toggle.clone().expect("arrow_fires без обработчика не срабатывает");
            let on_click = Rc::clone(&toggle);
            arrow_zone = arrow_zone.on_click(move |event, window, cx| {
                let activation = activation_from_click(event);
                on_click(activation, window, cx);
            });
            let on_invoke = Rc::clone(&toggle);
            arrow_zone = arrow_zone.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                on_invoke(SplitActivation::Keyboard, window, cx);
            });
            // UIA Expand/Collapse у элемента с `aria_expanded` идёт
            // действиями Expand/Collapse: без них жест диктора молчал.
            let on_expand = Rc::clone(&toggle);
            arrow_zone = arrow_zone.on_a11y_action(AccessibleAction::Expand, move |_data, window, cx| {
                on_expand(SplitActivation::Keyboard, window, cx);
            });
            let on_collapse = Rc::clone(&toggle);
            arrow_zone = arrow_zone.on_a11y_action(AccessibleAction::Collapse, move |_data, window, cx| {
                on_collapse(SplitActivation::Keyboard, window, cx);
            });
            let menu_open = self.menu_open;
            if menu_open {
                // Tab при открытом меню binding диспатчится раньше
                // клавишных слушателей: перехватываем FocusNext/FocusPrev
                // capture-фазой действия и останавливаем цикл Tab здесь.
                let on_cap = Rc::clone(&toggle);
                arrow_zone = arrow_zone.capture_action::<crate::a11y::FocusNext>(move |_action, window, cx| {
                    on_cap(SplitActivation::Close, window, cx);
                    cx.stop_propagation();
                });
                let on_cap = Rc::clone(&toggle);
                arrow_zone = arrow_zone.capture_action::<crate::a11y::FocusPrev>(move |_action, window, cx| {
                    on_cap(SplitActivation::Close, window, cx);
                    cx.stop_propagation();
                });
            }
            arrow_zone = arrow_zone.on_key_down(move |event, window, cx| {
                if let Some((activation, stop)) = arrow_key_action(&event.keystroke.key, menu_open) {
                    toggle(activation, window, cx);
                    if stop {
                        cx.stop_propagation();
                    }
                }
            });
        }

        let mut pill = div()
            .flex()
            .flex_row()
            .h(sizes::px(sizes::CONTROL_H))
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .border_1()
            .border_color(col(base.border.unwrap_or(TRANSPARENT)))
            .child(main_zone)
            .child(div().flex_none().w(sizes::px(1.0)).h_full().bg(col(divider_color(self.kind, &palette, enabled))))
            .child(arrow_zone);
        if let Some(min_w) = self.min_w {
            pill = pill.w(sizes::px(min_w));
        }

        // Обёртка снимает границы всей пилюли для меню вызывающего:
        // [`MenuState::capture`] берёт первого ребёнка, а правый край пилюли
        // при [`MenuAlign::End`](crate::menu::MenuAlign::End) — тот же, что у стрелки.
        let mut root = div().child(pill);
        if let Some(capture) = self.menu_capture {
            root = root.on_children_prepainted(move |bounds, window, cx| capture(bounds, window, cx));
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

    #[test]
    fn parts_get_stable_distinct_ids() {
        // Основная часть и стрелка — разные узлы с разными id: каждая со своим
        // фокусом. Перестройка той же пилюли даёт те же id, у другой пилюли — другие.
        let main = main_id("run-split");
        let arrow = arrow_id("run-split");
        assert_ne!(main, arrow);
        assert_eq!(main, main_id("run-split"));
        assert_eq!(arrow, arrow_id("run-split"));
        assert_ne!(main, ElementId::from("run-split"), "суффикс отличает часть от голого id");
        assert_ne!(arrow, ElementId::from("run-split"));
        assert_ne!(main_id("run-split"), main_id("stop-split"));
        assert_ne!(arrow_id("run-split"), arrow_id("stop-split"));
    }

    #[test]
    fn parts_fire_independently_and_never_when_disabled() {
        // Независимость: у каждой части свой обработчик и свой предикат.
        assert!(main_fires(true, true));
        assert!(!main_fires(true, false), "без обработчика основного действия каналы не вешаются");
        assert!(!main_fires(false, true), "отключённая основная часть не слушает ни мышь, ни клавиши, ни Invoke");
        assert!(arrow_fires(true, true));
        assert!(!arrow_fires(true, false), "без обработчика раскрытия стрелка не срабатывает");
        assert!(!arrow_fires(false, true), "отключённая стрелка меню не раскрывает");
        assert!(!main_fires(false, false));
        assert!(!arrow_fires(false, false));
    }

    #[test]
    fn arrow_keys_open_and_close_without_touching_activation_keys() {
        // Открытие со стрелок — в обе стороны, при любом состоянии меню:
        // закрыто — открыть к краю, открыто мышью — только сфокусировать край.
        for open in [false, true] {
            assert_eq!(arrow_key_action("down", open), Some((SplitActivation::OpenFirst, false)), "open {open}");
            assert_eq!(arrow_key_action("arrowdown", open), Some((SplitActivation::OpenFirst, false)));
            assert_eq!(arrow_key_action("up", open), Some((SplitActivation::OpenLast, false)));
            assert_eq!(arrow_key_action("arrowup", open), Some((SplitActivation::OpenLast, false)));
            // Enter/Space — не здесь: их клик синтезирует GPUI, свой путь дал бы дубль.
            assert_eq!(arrow_key_action("enter", open), None, "open {open}");
            assert_eq!(arrow_key_action("space", open), None, "open {open}");
            assert_eq!(arrow_key_action("a", open), None, "open {open}");
        }
        // Закрытие — только при открытом меню; Tab дополнительно останавливает
        // распространение, чтобы общий цикл в этот же такт фокус не унёс.
        assert_eq!(arrow_key_action("escape", true), Some((SplitActivation::Close, false)));
        assert_eq!(arrow_key_action("tab", true), Some((SplitActivation::Close, true)));
        // При закрытом меню Escape/Tab стрелка не перехватывает: Tab идёт по циклу.
        assert_eq!(arrow_key_action("escape", false), None);
        assert_eq!(arrow_key_action("tab", false), None);
    }

    #[test]
    fn click_channels_map_to_mouse_keyboard_and_touch() {
        // Синтезированный клик клавиатуры GPUI (Enter/Space) и Invoke по умолчанию —
        // Keyboard; мышь и тап — Mouse: обработчик вызывающего различает их.
        assert_eq!(activation_from_click(&ClickEvent::default()), SplitActivation::Keyboard);
        assert_eq!(
            activation_from_click(&ClickEvent::Keyboard(gpui::KeyboardClickEvent::default())),
            SplitActivation::Keyboard
        );
        assert_eq!(
            activation_from_click(&ClickEvent::Mouse(gpui::MouseClickEvent {
                down: gpui::MouseDownEvent::default(),
                up: gpui::MouseUpEvent::default(),
            })),
            SplitActivation::Mouse
        );
        assert_eq!(activation_from_click(&ClickEvent::Touch(gpui::TouchClickEvent::default())), SplitActivation::Mouse);
    }

    #[test]
    fn normal_styles_match_buttons_and_split_in_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            let primary = resolve(Kind::Primary, &p, State::Normal, true);
            assert_eq!(primary.fill, Some(p.accent));
            assert_eq!(primary.fg, p.on_accent);
            assert_eq!(primary.border, None);
            assert!(primary.semibold, "главная пилюля — полужирная, как главная кнопка");

            let secondary = resolve(Kind::Secondary, &p, State::Normal, true);
            assert_eq!(secondary.fill, Some(p.raised));
            assert_eq!(secondary.border, Some(p.border));
            assert_eq!(secondary.fg, p.text);
            assert!(!secondary.semibold);

            let ghost = resolve(Kind::Ghost, &p, State::Normal, true);
            assert_eq!(ghost.fill, None);
            assert_eq!(ghost.border, None);
            assert_eq!(ghost.fg, p.weak);

            let danger = resolve(Kind::Danger, &p, State::Normal, true);
            assert_eq!(danger.fill, Some(p.badge_fill(p.danger)));
            assert_eq!(danger.border, Some(dim(p.danger, 0.5)));
            assert_eq!(danger.fg, p.danger);
        }
    }

    #[test]
    fn hover_pressed_and_disabled_follow_the_kit() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());

            let primary_hover = resolve(Kind::Primary, &p, State::Hover, true);
            let target = if dark { WHITE } else { BLACK };
            assert_eq!(primary_hover.fill, Some(lerp(p.accent, target, 0.08)));
            assert_eq!(resolve(Kind::Primary, &p, State::Pressed, true).fill, Some(dim(p.accent, 0.85)));

            let secondary_hover = resolve(Kind::Secondary, &p, State::Hover, true);
            assert_eq!(secondary_hover.fill, Some(p.hover));
            assert_eq!(secondary_hover.border, Some(p.border_strong));
            assert_eq!(resolve(Kind::Secondary, &p, State::Pressed, true).fill, Some(p.border));

            let ghost_hover = resolve(Kind::Ghost, &p, State::Hover, true);
            assert_eq!(ghost_hover.fill, Some(p.hover));
            assert_eq!(ghost_hover.fg, p.text);

            // Danger: заливка и текст не меняются ни под курсором, ни под нажатием.
            for state in [State::Hover, State::Pressed] {
                let danger = resolve(Kind::Danger, &p, state, true);
                assert_eq!(danger.fill, Some(p.badge_fill(p.danger)));
                assert_eq!(danger.border, Some(p.danger));
                assert_eq!(danger.fg, p.danger);
            }

            // Отключённая — одна на все виды, как кнопка.
            for kind in [Kind::Primary, Kind::Secondary, Kind::Danger] {
                let style = resolve(kind, &p, State::Normal, false);
                assert_eq!(style.fill, Some(p.raised), "{kind:?}");
                assert_eq!(style.border, Some(p.border), "{kind:?}");
                assert_eq!(style.fg, p.faint, "{kind:?}");
            }
            let ghost_off = resolve(Kind::Ghost, &p, State::Normal, false);
            assert_eq!(ghost_off.fill, None);
            assert_eq!(ghost_off.fg, p.faint);

            // Разделитель: у главной — приглушённый on_accent, иначе border (anvil-ui).
            assert_eq!(divider_color(Kind::Primary, &p, true), dim(p.on_accent, 0.3), "dark {dark}");
            assert_eq!(divider_color(Kind::Secondary, &p, true), p.border);
            assert_eq!(divider_color(Kind::Ghost, &p, true), p.border);
            assert_eq!(divider_color(Kind::Danger, &p, true), p.border);
            assert_eq!(divider_color(Kind::Primary, &p, false), p.border, "отключённая — border всегда");
        }
    }

    #[test]
    fn enabled_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for kind in [Kind::Primary, Kind::Secondary, Kind::Danger] {
                    let style = resolve(kind, &p, State::Normal, true);
                    let fill = style.fill.expect("залитая пилюля");
                    let ratio = contrast(style.fg, fill);
                    assert!(ratio >= 4.5, "{kind:?} / {}: {ratio:.2}:1", accent.name);
                }
                let ghost = resolve(Kind::Ghost, &p, State::Normal, true);
                for under in [p.bg, p.card, p.surface] {
                    let ratio = contrast(ghost.fg, under);
                    assert!(ratio >= 4.5, "тихая на покое / {}: {ratio:.2}:1", accent.name);
                }
            }
        }
    }

    #[test]
    fn constructor_defaults_and_names() {
        let p = Palette::new(false, Accent::default());
        let split = SplitButton::primary(p, "run-split", "Запустить", "Другие профили…");
        assert_eq!(&*split.name, "Запустить");
        assert_eq!(&*split.menu_name, "Другие профили…");
        assert_eq!(split.label, split.name, "подпись по умолчанию — имя основной части");
        assert_eq!(split.icon, None);
        assert!(!split.disabled);
        assert!(!split.menu_open, "меню по умолчанию закрыто");
        assert_eq!(split.arrow_hint_text(), split.menu_name, "подсказка стрелки по умолчанию — её имя");

        let customized = SplitButton::secondary(p, "play-split", "Играть", "Другой профиль")
            .label("Играть · test")
            .icon(Some(Icon::Play))
            .arrow_tooltip("Другой профиль · ↓")
            .disabled(true);
        assert_eq!(&*customized.name, "Играть", "имя не выводится из подписи");
        assert_eq!(&*customized.label, "Играть · test");
        assert_eq!(customized.icon, Some(Icon::Play));
        assert_eq!(&*customized.arrow_hint_text(), "Другой профиль · ↓", "подсказка переопределяется отдельно");
        assert_eq!(&*customized.menu_name, "Другой профиль", "имя стрелки от подсказки не меняется");
        assert!(customized.disabled);
        assert!(!arrow_fires(!customized.disabled, true), "отключённая стрелка не раскрывает меню");
        assert!(!main_fires(!customized.disabled, true), "отключённая основная часть не срабатывает");
    }

    #[test]
    fn menu_state_snapshot_drives_expanded_and_keys() {
        let p = Palette::new(true, Accent::default());
        let mut state = MenuState::new();
        let closed = SplitButton::primary(p, "run-split", "Запустить", "Профили").menu_state(&state);
        assert!(!closed.menu_open);
        assert!(closed.menu_capture.is_some(), "захват границ пилюли для меню поставлен");

        state.set_open(true);
        let open = SplitButton::primary(p, "run-split", "Запустить", "Профили").menu_state(&state);
        assert!(open.menu_open, "aria_expanded и клавиши видят открытое меню");
        assert_eq!(arrow_key_action("tab", open.menu_open), Some((SplitActivation::Close, true)));

        // Явный снимок без MenuState — тот же смысл для клавиш.
        let flagged = SplitButton::ghost(p, "g-split", "Тихо", "Меню").menu_open(true);
        assert!(flagged.menu_open);
        assert!(flagged.menu_capture.is_none(), "без MenuState захват остаётся на вызывающем");
    }

    /// Схема ухода вызывающего (таймером владеет он, см. шапку модуля) на
    /// чистом [`MenuState`]: снимок пилюли в уходе уже «закрыто», быстрое
    /// переоткрытие меняет поколение, и таймер прошлого ухода его не гасит.
    #[test]
    fn closing_snapshot_and_fast_reopen_follow_menu_state() {
        let p = Palette::new(false, Accent::default());
        let mut state = MenuState::new();
        state.set_open(true);
        let shown = state.generation();

        state.begin_close();
        assert!(!state.is_open() && state.is_closing() && state.is_visible(), "уход — ещё видимо, уже не открыто");
        assert_ne!(state.generation(), shown, "начало ухода — новое поколение анимации");
        let closing_generation = state.generation();

        // Снимок пилюли в уходе: aria_expanded false, Tab стрелка не перехватывает.
        let snapshot = SplitButton::primary(p, "run-split", "Запустить", "Профили").menu_state(&state);
        assert!(!snapshot.menu_open);
        assert_eq!(arrow_key_action("tab", snapshot.menu_open), None);

        // Быстрое переоткрытие посреди ухода: уход сброшен, поколение новое.
        state.set_open(true);
        assert!(state.is_open() && !state.is_closing());
        assert_ne!(state.generation(), closing_generation);

        // Уход снова: таймер прошлого ухода (поколение closing_generation)
        // срабатывает первым и актуальный уход не завершает; свой таймер — завершает.
        state.begin_close();
        let current = state.generation();
        if state.generation() == closing_generation {
            state.finish_close();
        }
        assert!(state.is_closing(), "старый таймер уход не завершает");
        if state.generation() == current {
            state.finish_close();
        }
        assert!(!state.is_visible());
    }

    #[test]
    fn sizes_match_anvil_ui_split_button() {
        assert_eq!(sizes::CONTROL_H, 30.0, "высота пилюли — высота кнопки (GPUI-KIT §6)");
        assert_eq!(ARROW_W, 28.0, "зона стрелки в split_button у anvil-ui");
        assert_eq!(PAD_X, 12.0, "боковой отступ, как у кнопок");
        assert_eq!(ICON_GAP, 7.0, "зазор значок-подпись в anvil-ui");
        assert_eq!(sizes::ICON_IN_CONTROL, 16.0, "значки основной части и стрелки — 16");
        assert_eq!(sizes::RADIUS_CONTROL, 6.0, "радиус пилюли — радиус кнопки");
    }
}
