//! Ползунок [`Slider`] и тип заливки [`SliderFill`] — перенос `Slider`/
//! `SliderFill`/`slider` из `crates/anvil-ui/src/widgets.rs` (там это
//! `Slider::new(&mut value, range)….show(ui)` и короткий путь `slider(ui, …)`).
//! В GPUI компонент контролируемый, как [`crate::Switch`] и [`crate::Select`]:
//! значение хранит вид программы и каждый кадр передаёт его в конструктор,
//! ползунок только просит новое значение через
//! [`Slider::on_change`] ровно один раз на смену (мышь, клавиши, колесо и
//! дерево доступности идут одним ядром [`should_emit`]). Свободной функции
//! `slider()` здесь нет: `&mut f32` из egui негде держать, её роль —
//! `Slider::new(…).text(…).on_change(cx, |this, v, _w, cx| { this.v = v; cx.notify(); })`.
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md` §4/§7:
//! высота 24 ([`sizes::SLIDER_H`]), дорожка 4 `border_strong` радиусом 2,
//! заливка `accent`, ручка кругом 14 (под курсором и при перетаскивании 16)
//! цвета заливки с кольцом 2 `card`, по 8 px от краёв зоны дорожки до её
//! концов; метка середины (заливка [`SliderFill::Center`]) — 2 × 12 `weak`;
//! полоска уровня [`.level`](Slider::level) — 2 `accent_text` под дорожкой;
//! значение справа моноширинным 12.5 `weak` в колонке не уже 44 через 10 от
//! дорожки — дорожка не прыгает между «5%» и «100%». Движения нет (в egui
//! ползунок тоже статичен): значение встаёт сразу, при «меньше движения»
//! выглядит так же, кадров в покое компонент не просит.
//!
//! Управление (как в наборе): щелчок и перетаскивание по дорожке; в фокусе
//! ←/→ и ↑/↓ — шаг ([`.step`](Slider::step), по умолчанию сотая диапазона),
//! PageUp/PageDown — крупный шаг ([`.page`](Slider::page), по умолчанию пять
//! шагов), Home/End — края; колесо над ползунком — шаг на щелчок колеса, и
//! страница под ним при этом не прокручивается ([`wheel_steps`],
//! распространение колеса и клавиш глушится). Значение прилипает к сетке
//! шага только при движении: фокус без клавиш его не трогает. Щелчок по
//! дорожке сразу ставит ручку туда, куда щелкнули, и берёт фокус.
//! Квадратичная шкала ([`.quadratic`](Slider::quadratic), только с заливкой
//! от начала): место на дорожке — корень доли диапазона, стрелки и колесо
//! по-прежнему шагают по значению.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3): палитра, `id` и имя
//! для диктора — обязательные аргументы конструктора; конструктор сам ставит
//! роль `Slider`, имя, минимум/максимум, значение, шаг и фокус с остановкой
//! Tab. Из дерева доступности ползунок двигают действия `Increment`/
//! `Decrement` (по шагу) и `SetValue` (число — на сетку шага). Отключённый
//! ([`.disabled`](Slider::disabled)) узел в дереве остаётся, но фокуса,
//! остановки Tab, курсора-руки и обработчиков нет; приглушённый
//! ([`.dimmed`](Slider::dimmed)) работает, но заливка — `faint` и полоски
//! уровня нет (родитель выключен или «без звука»). Палитра обязательна: без
//! неё ползунок на этапе компиляции не собирается, тёмная не подставляется.
//!
//! Границы зоны дорожки сообщает сама отрисовка (canvas в препеинте), а
//! живут они — вместе с флагом перетаскивания и роста ручки — в
//! персистентном [`SliderState`] вида (как `MenuState` у меню): вид создаёт
//! его один раз и передаёт клон каждый кадр ([`.state`](Slider::state)).
//! Состояние на кадр сбрасывалось бы перерисовкой по `on_change` после
//! первой смены значения — драг умирал, ручка не росла (находка судьи
//! по 4dcaea4, P1-1; драг дополнительно выводится из `pressed_button`
//! события движения). Поэтому ширина может быть «на всю ширину родителя»
//! без явного числа, а непрерывное перетаскивание по дорожке работает
//! через все кадры. Перетаскивание за край элемента мыши не ловит (у
//! GPUI нет оконного mouse-move слушателя у `RenderOnce`): отпускание
//! вне ползунка прекращается следующим движением над ним без нажатой
//! кнопки — это зафиксировано в [`SliderState`] и тестами состояния.
//!
//! Подключение:
//!
//! ```text
//! // в lib.rs набора:
//! pub mod slider;
//! pub use slider::{Slider, SliderFill, SliderState};
//!
//! // в состоянии вида — значение, ручка фокуса и SliderState на каждый ползунок:
//! // отрисовка (значение хранит вид):
//! Slider::new(palette, "volume", tr(lang, "Громкость"), self.volume, 0.0..=1.0)
//!     .step(0.02)
//!     .text(format!("{:.0}%", self.volume * 100.0))
//!     .width(260.0)
//!     .focus(self.focus_volume.clone())
//!     .state(self.state_volume.clone())
//!     .on_change(cx, |this, value, _window, cx| { this.volume = value; cx.notify(); })
//! Slider::new(palette, "balance", tr(lang, "Баланс"), self.balance, -1.0..=1.0)
//!     .center()
//!     .text(balance_words(self.balance, lang))
//!     .focus(self.focus_balance.clone())
//!     .state(self.state_balance.clone())
//!     .on_change(cx, |this, value, _window, cx| { this.balance = value; cx.notify(); })
//! ```

use std::cell::{Cell, RefCell};
use std::ops::RangeInclusive;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, App, Bounds, Edges, ElementId, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Rgba, Role, ScrollDelta, SharedString, Window, canvas, div, point,
    px,
};

use crate::a11y::Semantics;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{MONO, Role as TextRole};

/// Откуда идёт заливка ползунка (как `SliderFill` в egui-наборе).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SliderFill {
    /// От начала: громкость, яркость, доля.
    #[default]
    Start,
    /// От середины, с меткой середины: баланс, сдвиг, ±. Значение тогда —
    /// словами («Центр», «Л 20») через [`.text`](Slider::text).
    Center,
}

/// Высота элемента ползунка, px (в egui-наборе зона выделяется высотой 24).
const H: f32 = sizes::SLIDER_H;
/// Толщина дорожки, px.
const TRACK_H: f32 = 4.0;
/// Скругление дорожки, px: половина толщины.
const TRACK_RADIUS: f32 = TRACK_H / 2.0;
/// Диаметр ручки в покое, px (круг радиуса 7).
const KNOB_D: f32 = 14.0;
/// Диаметр ручки под курсором и при перетаскивании, px (радиус 8).
const KNOB_D_GROWN: f32 = 16.0;
/// Толщина кольца ручки, px: рисуется кругом `card` на 2 px шире ручки
/// (кольцо шириной 2 в egui стоит по окружности ручки).
const KNOB_RING_W: f32 = 2.0;
/// Отступ дорожки от краёв зоны ползунка, px: ручка в краях не вылезает за зону.
const SIDE_INSET: f32 = 8.0;
/// Зазор между дорожкой и колонкой значения, px.
const VALUE_GAP: f32 = 10.0;
/// Минимальная ширина колонки значения справа, px: «100%» и «Л 100» не
/// сдвигают дорожку (`.text` — `SLIDER_VALUE_W` в egui-наборе).
const VALUE_COL_MIN_W: f32 = 44.0;
/// Ширина метки середины, px.
const CENTER_MARK_W: f32 = 2.0;
/// Высота метки середины, px: ±6 от центра дорожки.
const CENTER_MARK_H: f32 = 12.0;
/// Толщина полоски уровня под дорожкой, px.
const LEVEL_H: f32 = 2.0;
/// Зазор полоски уровня под дорожкой, px: от низа дорожки до её верха.
const LEVEL_GAP: f32 = 2.0;
/// Колесо в пикселях на один щелчок (в egui — `delta.y / 50.0` для
/// `MouseWheelUnit::Pixel`).
const WHEEL_PIXELS_PER_NOTCH: f32 = 50.0;

/// Единое ядро смены значения: обработчик вида, доведённый до сигнатуры
/// «новое значение, окно, app» через слабую ссылку на вид вызывающего.
type Core = Rc<dyn Fn(f32, &mut Window, &mut App)>;
/// Перерисовка вида без смены значения (рост ручки под курсором).
type Notify = Rc<dyn Fn(&mut App)>;

/// Личность ползунка: статическая пара ([`Semantics`]) или списочная —
/// составной стабильный [`ElementId`] и владеющее имя.
enum Identity {
    Static(Semantics),
    Owned { id: ElementId, name: SharedString },
}

/// Персистентное состояние ползунка в виде программы — по образцу
/// [`crate::MenuState`]: границы зоны дорожки из последнего препеинта,
/// идёт ли перетаскивание и курсор ли над ползунком (рост ручки 14 → 16).
/// Живёт в состоянии вида, создаётся один раз ([`SliderState::new`]) и
/// передаётся в ползунок каждый кадр ([`.state`](Slider::state), клон —
/// дешёвая ручка на общие ячейки): созданные на кадр ячейки сбрасывались
/// бы каждой перерисовкой по `on_change`, и непрерывный драг умирал
/// после первой смены значения (находка судьи по 4dcaea4, P1-1).
/// Без состояния у включённого ползунка — ошибка отладочной сборки:
/// драг при этом ещё выводится из `pressed_button` события движения,
/// но границы и рост ручки между кадрами не переживут.
#[derive(Debug, Clone, Default)]
pub struct SliderState {
    bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    dragging: Rc<Cell<bool>>,
    hovered: Rc<Cell<bool>>,
}

/// Исход движения мыши одним ядром состояния: новое значение, конец
/// перетаскивания, курсор впервые над ползунком или ничего.
#[derive(Debug, Clone, Copy, PartialEq)]
enum MoveOutcome {
    Value(f32),
    DragEnded,
    HoverGrown,
    Nothing,
}

impl SliderState {
    /// Пустое состояние: без границ (первый препеинт их поставит), без драга.
    pub fn new() -> SliderState {
        SliderState::default()
    }

    /// Идёт ли перетаскивание сейчас.
    pub fn is_dragging(&self) -> bool {
        self.dragging.get()
    }

    /// Стоит ли курсор над ползунком сейчас.
    pub fn is_hovered(&self) -> bool {
        self.hovered.get()
    }

    /// Ручка увеличена (16): курсор над ползунком или идёт перетаскивание.
    pub fn is_grown(&self) -> bool {
        self.dragging.get() || self.hovered.get()
    }

    /// Границы зоны дорожки из препеинта canvas — единый источник для
    /// обработчиков мыши на все кадры до следующего препеинта.
    fn set_bounds(&self, bounds: Bounds<Pixels>) {
        *self.bounds.borrow_mut() = Some(bounds);
    }

    /// Значение по абсолютной координате x окна в сохранённых границах;
    /// до первого препеинта границ нет — `None`.
    fn value_at(&self, x: f32, lo: f32, hi: f32, quadratic: bool, step: f32) -> Option<f32> {
        let area = (*self.bounds.borrow())?;
        Some(value_at_position(x, area.left().as_f32(), area.size.width.as_f32(), lo, hi, quadratic, step))
    }

    /// Щелчок: перетаскивание начато (ручка растёт до отпускания), значение —
    /// по месту щелчка, если границы уже известны.
    fn begin_drag(&self, x: f32, lo: f32, hi: f32, quadratic: bool, step: f32) -> Option<f32> {
        self.dragging.set(true);
        self.hovered.set(true);
        self.value_at(x, lo, hi, quadratic, step)
    }

    /// Движение мыши. Зажатая кнопка сама означает перетаскивание (выводится
    /// из события, поэтому драг не зависит от кадров между событиями);
    /// движение без кнопки во время драга — отпускание вне элемента,
    /// «зависшее» перетаскивание прекращается; без драга — рост ручки.
    fn drag_move(&self, x: f32, pressed: bool, lo: f32, hi: f32, quadratic: bool, step: f32) -> MoveOutcome {
        if pressed {
            self.dragging.set(true);
            self.hovered.set(true);
            return self.value_at(x, lo, hi, quadratic, step).map_or(MoveOutcome::Nothing, MoveOutcome::Value);
        }
        if self.dragging.get() {
            self.dragging.set(false);
            self.hovered.set(false);
            return MoveOutcome::DragEnded;
        }
        if !self.hovered.get() {
            self.hovered.set(true);
            return MoveOutcome::HoverGrown;
        }
        MoveOutcome::Nothing
    }

    /// Отпускание кнопки: драг и рост сняты; возвращает, была ли ручка
    /// увеличена (вызывающий перерисует вид, чтобы она вернулась к 14).
    fn end_drag(&self) -> bool {
        let was_grown = self.is_grown();
        self.dragging.set(false);
        self.hovered.set(false);
        was_grown
    }

    /// Курсор ушёл с элемента: рост снят, если перетаскивания нет (во время
    /// драга курсор мог выйти за край — ручка остаётся увеличенной).
    fn exit(&self) -> bool {
        !self.dragging.get() && self.hovered.replace(false)
    }
}

/// Ползунок: дорожка `border_strong`, заливка `accent`, ручка 14 (под
/// курсором 16), значение числом справа. Собирается конструктором,
/// свойства — цепочкой, рендер — через `RenderOnce`, как принято в наборе.
/// Компонент контролируемый: значение хранит вид программы, ползунок только
/// просит новое через [`Slider::on_change`].
#[derive(IntoElement)]
pub struct Slider {
    identity: Identity,
    palette: Palette,
    value: f32,
    range: RangeInclusive<f32>,
    step: Option<f32>,
    page: Option<f32>,
    fill: SliderFill,
    width: Option<f32>,
    text: Option<SharedString>,
    level: Option<f32>,
    quadratic: bool,
    dimmed: bool,
    disabled: bool,
    focus: Option<FocusHandle>,
    state: Option<SliderState>,
    change: Option<Core>,
    notify: Option<Notify>,
}

impl Slider {
    /// Ползунок: палитра, `id` узла, имя для диктора, значение и диапазон —
    /// обязательны. Имя непустое (проверяет `Semantics::interactive`).
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        value: f32,
        range: RangeInclusive<f32>,
    ) -> Slider {
        Slider::from_identity(Identity::Static(Semantics::interactive(id, name)), value, range, palette)
    }

    /// Списочный ползунок: стабильный составной `id` и владеющее имя — как у
    /// [`crate::Switch::at`].
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        value: f32,
        range: RangeInclusive<f32>,
    ) -> Slider {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "ползунок без имени для диктора");
        Slider::from_identity(Identity::Owned { id, name }, value, range, palette)
    }

    fn from_identity(identity: Identity, value: f32, range: RangeInclusive<f32>, palette: Palette) -> Slider {
        Slider {
            identity,
            palette,
            value,
            range,
            step: None,
            page: None,
            fill: SliderFill::Start,
            width: None,
            text: None,
            level: None,
            quadratic: false,
            dimmed: false,
            disabled: false,
            focus: None,
            state: None,
            change: None,
            notify: None,
        }
    }

    /// Узел ползунка: статический `id` как есть, списочный — составной.
    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn element_id(&self) -> ElementId {
        match &self.identity {
            Identity::Static(semantics) => ElementId::from(semantics.id().unwrap_or_default()),
            Identity::Owned { id, .. } => id.clone(),
        }
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично.
    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn accessible_name(&self) -> SharedString {
        match &self.identity {
            Identity::Static(semantics) => SharedString::from(semantics.name().unwrap_or_default()),
            Identity::Owned { name, .. } => name.clone(),
        }
    }

    /// Шаг стрелок, колеса и сетка, к которой прилипает значение. По
    /// умолчанию — сотая диапазона ([`effective_step`]).
    pub fn step(mut self, step: f32) -> Slider {
        self.step = Some(step);
        self
    }

    /// Крупный шаг PageUp/PageDown. По умолчанию — пять шагов ([`effective_page`]).
    pub fn page(mut self, page: f32) -> Slider {
        self.page = Some(page);
        self
    }

    /// Заливка от середины с меткой середины 2 × 12 `weak`.
    pub fn center(mut self) -> Slider {
        self.fill = SliderFill::Center;
        self
    }

    /// Откуда идёт заливка (то же, что [`Slider::center`]).
    pub fn fill(mut self, fill: SliderFill) -> Slider {
        self.fill = fill;
        self
    }

    /// Ширина вместе с колонкой значения, px. По умолчанию — вся доступная
    /// ширина родителя.
    pub fn width(mut self, width: f32) -> Slider {
        self.width = Some(width.max(0.0));
        self
    }

    /// Значение справа, моноширинным 12.5 `weak`: «45%», «Центр», «Л 20».
    /// Колонка не уже 44, чтобы дорожка не прыгала; без неё дорожка — на всю
    /// ширину. Та же строка уходит в `aria_value` дерева доступности.
    pub fn text(mut self, text: impl Into<SharedString>) -> Slider {
        self.text = Some(text.into());
        self
    }

    /// Уровень сигнала — доля диапазона 0..1: полоска 2 `accent_text` под
    /// дорожкой (громкость: что сейчас звучит; на квадратичной шкале — по
    /// той же шкале). У приглушённого и недоступного полоски нет.
    pub fn level(mut self, level: f32) -> Slider {
        self.level = Some(level);
        self
    }

    /// Квадратичная шкала: место на дорожке — корень доли диапазона (середина
    /// дорожки — четверть значения), тихое точнее. Только с заливкой от
    /// начала; стрелки и колесо по-прежнему шагают по значению.
    pub fn quadratic(mut self, quadratic: bool) -> Slider {
        self.quadratic = quadratic;
        self
    }

    /// Приглушить заливку до `faint`: родитель выключен или «без звука».
    /// Ползунок при этом работает; полоски уровня нет.
    pub fn dimmed(mut self, dimmed: bool) -> Slider {
        self.dimmed = dimmed;
        self
    }

    /// Отключённый ползунок: заливка `faint`, без фокуса, остановки Tab,
    /// курсора-руки и обработчиков — мышь, клавиши, колесо и Invoke его не
    /// двигают. Узел с ролью, именем, диапазоном и значением в дереве
    /// остаётся.
    pub fn disabled(mut self, disabled: bool) -> Slider {
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]). Необязательна только у
    /// отключённого ползунка, который в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> Slider {
        self.focus = Some(focus);
        self
    }

    /// Персистентное состояние ползунка из состояния вида
    /// ([`SliderState::new`], один на ползунок, клон каждый кадр — как
    /// `MenuState` у меню). Без него у включённого ползунка драг ещё
    /// выводится из кнопки события, но границы дорожки и рост ручки
    /// 14 → 16 между кадрами не переживут (ячейки на кадр сбрасывает
    /// перерисовка по `on_change`); отключённому состоянию не нужно.
    pub fn state(mut self, state: SliderState) -> Slider {
        self.state = Some(state);
        self
    }

    /// Смена значения: зовётся ровно один раз на смену — щелчок и
    /// перетаскивание, стрелки/Page/Home/End в фокусе, колесо над ползунком
    /// и Increment/Decrement/SetValue из дерева доступности. Повтор того же
    /// значения после прилипания к сетке, отключённый и ползунок без
    /// обработчика обработчик не зовут. Контракт: поставить новое значение
    /// в состояние вида и `cx.notify()` — вид переложит его в компонент
    /// следующим кадром.
    pub fn on_change<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, f32, &mut Window, &mut Context<V>) + 'static,
    ) -> Slider
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let view = cx.entity().downgrade();
        let core_handler = Rc::clone(&handler);
        let core_view = view.clone();
        self.change = Some(Rc::new(move |value, window, cx| {
            let _ = core_view.update(cx, |view, cx| core_handler.borrow_mut()(view, value, window, cx));
        }));
        self.notify = Some(Rc::new(move |cx| {
            let _ = view.update(cx, |_view, cx| cx.notify());
        }));
        self
    }
}

/// Приведённый диапазон: концы по возрастанию, неконечные и NaN отброшены.
/// Вырожденный (`lo == hi`) остаётся вырожденным: значение тогда — его конец.
fn normalized_range(range: RangeInclusive<f32>) -> (f32, f32) {
    let a = *range.start();
    let b = *range.end();
    let a = if a.is_finite() { a } else { 0.0 };
    let b = if b.is_finite() { b } else { a + 1.0 };
    if a <= b { (a, b) } else { (b, a) }
}

/// Значение, зажатое в диапазон: NaN — в начало, края — к краям.
fn clamped_value(value: f32, lo: f32, hi: f32) -> f32 {
    if value.is_nan() { lo } else { value.clamp(lo, hi) }
}

/// Шаг: явно заданный положительный конечный, иначе сотая диапазона
/// (в egui — `span / 100`, но не меньше EPSILON).
fn effective_step(lo: f32, hi: f32, step: Option<f32>) -> f32 {
    let span = (hi - lo).max(f32::EPSILON);
    match step {
        Some(s) if s > 0.0 && s.is_finite() => s,
        _ => span / 100.0,
    }
    .max(f32::EPSILON)
}

/// Крупный шаг: явно заданный неотрицательный конечный, иначе пять шагов.
fn effective_page(step: f32, page: Option<f32>) -> f32 {
    match page {
        Some(p) if p >= 0.0 && p.is_finite() => p,
        _ => step * 5.0,
    }
}

/// Прилипнуть к сетке шага от начала диапазона и зажать в диапазон — та же
/// формула, что `snap` в egui-наборе. Фокус и рендер значение не двигают:
/// сетка применяется только здесь, в ответ на движение.
fn snap_value(value: f32, lo: f32, hi: f32, step: f32) -> f32 {
    if hi <= lo {
        return lo;
    }
    let v = if value.is_nan() { lo } else { value };
    (lo + ((v - lo) / step).round() * step).clamp(lo, hi)
}

/// Доля диапазона 0..1, зажатая.
fn fraction_of(value: f32, lo: f32, hi: f32) -> f32 {
    let span = hi - lo;
    if span <= 0.0 {
        return 0.0;
    }
    ((clamped_value(value, lo, hi) - lo) / span).clamp(0.0, 1.0)
}

/// Место на дорожке (0..1) по значению: на квадратичной шкале — корень доли.
fn share_of(value: f32, lo: f32, hi: f32, quadratic: bool) -> f32 {
    let share = fraction_of(value, lo, hi);
    if quadratic { share.sqrt() } else { share }
}

/// Значение по месту на дорожке (обратная [`share_of`]): квадратичная шкала
/// возводит долю в квадрат, затем значение прилипает к сетке шага.
fn value_at_share(share: f32, lo: f32, hi: f32, quadratic: bool, step: f32) -> f32 {
    let span = hi - lo;
    if span <= 0.0 {
        return lo;
    }
    let t = if share.is_nan() { 0.0 } else { share.clamp(0.0, 1.0) };
    let fraction = if quadratic { t * t } else { t };
    snap_value(lo + fraction * span, lo, hi, step)
}

/// Значение по абсолютной координате x окна: зона дорожки — от левого края
/// зоны плюс [`SIDE_INSET`] до правого минус столько же; за краями — зажато.
fn value_at_position(x: f32, area_left: f32, area_width: f32, lo: f32, hi: f32, quadratic: bool, step: f32) -> f32 {
    let (left, width) = track_span(area_left, area_width);
    let share = ((x - left) / width.max(1.0)).clamp(0.0, 1.0);
    value_at_share(share, lo, hi, quadratic, step)
}

/// Границы дорожки внутри зоны ползунка: `(левый край, ширина)` в px.
fn track_span(area_left: f32, area_width: f32) -> (f32, f32) {
    (area_left + SIDE_INSET, (area_width - 2.0 * SIDE_INSET).max(1.0))
}

/// Начало заливки на дорожке (доля ширины): от начала — 0, от середины — 0.5.
fn fill_origin(fill: SliderFill) -> f32 {
    match fill {
        SliderFill::Start => 0.0,
        SliderFill::Center => 0.5,
    }
}

/// Движение клавиши в фокусе ползунка. Стрелки — шаг, PageUp/PageDown —
/// крупный шаг, Home/End — края; значение двигает [`apply_move`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyMove {
    Step(i32),
    Page(i32),
    Home,
    End,
}

/// Клавиша ползунка по имени GPUI (`event.keystroke.key`): пары направлений
/// и обе записи `pageup`/`pagedown`. Свои обработчики стрелок у фокуса
/// ползунка ставят все каналы набора одинаково (см. `choice::key_direction`),
/// а PageUp/PageDown в GPUI приходят именем `pageup`/`pagedown`.
fn key_move(key: &str) -> Option<KeyMove> {
    match key {
        "right" | "arrowright" | "up" | "arrowup" => Some(KeyMove::Step(1)),
        "left" | "arrowleft" | "down" | "arrowdown" => Some(KeyMove::Step(-1)),
        "pageup" | "page-up" | "page_up" => Some(KeyMove::Page(1)),
        "pagedown" | "page-down" | "page_down" => Some(KeyMove::Page(-1)),
        "home" => Some(KeyMove::Home),
        "end" => Some(KeyMove::End),
        _ => None,
    }
}

/// Новое значение после движения клавиши: шаги прилипают к сетке, Home/End
/// ставят края как есть (края сетки не касаются и в egui).
fn apply_move(value: f32, lo: f32, hi: f32, step: f32, page: f32, mv: KeyMove) -> f32 {
    match mv {
        KeyMove::Step(n) => snap_value(value + n as f32 * step, lo, hi, step),
        KeyMove::Page(n) => snap_value(value + n as f32 * page, lo, hi, step),
        KeyMove::Home => lo,
        KeyMove::End => hi,
    }
}

/// Щелчки колеса: строки — как есть, пиксели — по 50 на щелчок (как в
/// egui); дробь округляется, ненулевое движение — не меньше одного шага.
fn wheel_steps(delta: ScrollDelta) -> i32 {
    let notches = match delta {
        ScrollDelta::Lines(point) => point.y,
        ScrollDelta::Pixels(point) => point.y.as_f32() / WHEEL_PIXELS_PER_NOTCH,
    };
    if notches == 0.0 || !notches.is_finite() { 0 } else { (notches.signum() * notches.abs().round().max(1.0)) as i32 }
}

/// Значение для дерева доступности: зажатое в диапазон, как `f64`.
fn aria_numeric(value: f32, lo: f32, hi: f32) -> f64 {
    f64::from(clamped_value(value, lo, hi))
}

/// Сработает ли смена сейчас: включён, обработчик поставлен, значение после
/// сетки изменилось. Один предикат на все каналы (мышь, клавиши, колесо,
/// Invoke) — выключенный не слушает ни один, повтор не зовёт обработчик.
fn should_emit(enabled: bool, has_handler: bool, old: f32, new: f32) -> bool {
    enabled && has_handler && new != old && new.is_finite()
}

/// Цвет заливки и ручки: `accent` у включённого неприглушённого, иначе `faint`.
fn fill_color(palette: &Palette, dimmed_or_disabled: bool) -> Rgba {
    if dimmed_or_disabled { palette.faint } else { palette.accent }
}

/// Сообщение об изменении (если предикат [`should_emit`] пустил): одно ядро
/// на все каналы ввода.
fn emit(change: &Option<Core>, enabled: bool, old: f32, new: f32, window: &mut Window, cx: &mut App) {
    if should_emit(enabled, change.is_some(), old, new)
        && let Some(handler) = change
    {
        handler(new, window, cx);
    }
}

/// Залитая квад-фигура на canvas одним местом: скругление — радиус, рамок нет.
fn paint_quad(window: &mut Window, bounds: Bounds<Pixels>, radius: f32, color: Rgba) {
    window.paint_quad(PaintQuad {
        bounds,
        corner_radii: gpui::Corners::all(px(radius)),
        background: gpui::Hsla::from(color).into(),
        border_widths: Edges::all(px(0.0)),
        border_color: color.into(),
        border_style: gpui::BorderStyle::default(),
    });
}

/// Нарисовать ползунок на canvas по границам зоны: дорожка, метка середины,
/// заливка, полоска уровня и ручка с кольцом — painter egui-набора числами.
#[allow(clippy::too_many_arguments)] // один вызов из рендера, все числа зоны — параметры вида
fn paint_slider(
    window: &mut Window,
    area: Bounds<Pixels>,
    palette: Palette,
    value: f32,
    lo: f32,
    hi: f32,
    fill_kind: SliderFill,
    quadratic: bool,
    level: Option<f32>,
    fill: Rgba,
    grown: bool,
) {
    let (track_left, track_width) = track_span(area.left().as_f32(), area.size.width.as_f32());
    let center_y = area.center().y;
    let track =
        Bounds::new(point(px(track_left), center_y - px(TRACK_H / 2.0)), gpui::size(px(track_width), px(TRACK_H)));
    paint_quad(window, track, TRACK_RADIUS, palette.border_strong);

    if matches!(fill_kind, SliderFill::Center) {
        let mark = Bounds::new(
            point(px(track_left + track_width / 2.0 - CENTER_MARK_W / 2.0), center_y - px(CENTER_MARK_H / 2.0)),
            gpui::size(px(CENTER_MARK_W), px(CENTER_MARK_H)),
        );
        paint_quad(window, mark, CENTER_MARK_W / 2.0, palette.weak);
    }

    let share = share_of(value, lo, hi, quadratic);
    let origin = fill_origin(fill_kind);
    let fill_left = track_left + track_width * origin.min(share);
    let fill_width = track_width * (origin.max(share) - origin.min(share));
    if fill_width > 0.0 {
        let filled = Bounds::new(point(px(fill_left), track.top()), gpui::size(px(fill_width), px(TRACK_H)));
        paint_quad(window, filled, TRACK_RADIUS, fill);
    }

    if let Some(level) = level {
        let level_share = share_of(lo + level.clamp(0.0, 1.0) * (hi - lo).max(0.0), lo, hi, quadratic);
        if level_share > 0.0 {
            let line = Bounds::new(
                point(px(track_left), track.bottom() + px(LEVEL_GAP)),
                gpui::size(px(track_width * level_share), px(LEVEL_H)),
            );
            paint_quad(window, line, LEVEL_H / 2.0, palette.accent_text);
        }
    }

    let knob_d = if grown { KNOB_D_GROWN } else { KNOB_D };
    let knob_x = track_left + track_width * share;
    let ring_d = knob_d + KNOB_RING_W;
    let ring =
        Bounds::new(point(px(knob_x - ring_d / 2.0), center_y - px(ring_d / 2.0)), gpui::size(px(ring_d), px(ring_d)));
    paint_quad(window, ring, ring_d / 2.0, palette.card);
    let knob =
        Bounds::new(point(px(knob_x - knob_d / 2.0), center_y - px(knob_d / 2.0)), gpui::size(px(knob_d), px(knob_d)));
    paint_quad(window, knob, knob_d / 2.0, fill);
}

/// Ширина текста значения на экране (для колонки справа): шейпинг тем же
/// приёмом, что роли текста, — моноширинный 12.5. Без окна ширину не узнать,
/// поэтому колонка получает не уже [`VALUE_COL_MIN_W`] и измеренную строку.
fn text_width(text: &str, window: &Window) -> f32 {
    let run = gpui::TextRun { len: text.len(), font: MONO.font(), color: gpui::black(), ..Default::default() };
    f32::from(window.text_system().shape_line(text.to_owned().into(), MONO.size_px(), &[run], None).width)
}

impl RenderOnce for Slider {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let Slider {
            identity,
            palette,
            value,
            range,
            step,
            page,
            fill: fill_kind,
            width,
            text,
            level,
            quadratic,
            dimmed,
            disabled,
            focus,
            state,
            change,
            notify,
        } = self;
        debug_assert!(
            disabled || focus.is_some(),
            "ползунок без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))"
        );
        debug_assert!(
            disabled || state.is_some(),
            "ползунок без состояния: границы дорожки и рост ручки живут между кадрами только в SliderState вида, передайте .state(state.clone())"
        );
        // Без явного состояния — одно-кадровый запасной (см. Slider::state):
        // драг при этом выводится из pressed_button события, но рост ручки
        // и границы между кадрами не переживут.
        let state = state.unwrap_or_default();
        let id = match &identity {
            Identity::Static(semantics) => ElementId::from(semantics.id().unwrap_or_default()),
            Identity::Owned { id, .. } => id.clone(),
        };
        let name: SharedString = match &identity {
            Identity::Static(semantics) => SharedString::from(semantics.name().unwrap_or_default()),
            Identity::Owned { name, .. } => name.clone(),
        };
        debug_assert!(!name.is_empty(), "ползунок без имени для диктора");

        let (lo, hi) = normalized_range(range);
        let step_eff = effective_step(lo, hi, step);
        let page_eff = effective_page(step_eff, page);
        let shown_value = clamped_value(value, lo, hi);
        let enabled = !disabled;
        let dimmed_now = dimmed || !enabled;
        let fill = fill_color(&palette, dimmed_now);
        let level_shown = if dimmed_now { None } else { level.filter(|l| *l > 0.0) };

        // Границы зоны дорожки и рост ручки живут в персистентном
        // SliderState вида: canvas пишет границы при отрисовке, а
        // обработчики мыши и рисование читают одни и те же ячейки на
        // всех кадрах (клон состояния в каждом кадре — та же ручка).
        let prepaint_state = state.clone();
        let paint_state = state.clone();
        let draw = canvas(
            move |bounds, _window, _cx| {
                prepaint_state.set_bounds(bounds);
            },
            move |bounds, _state, window, _cx| {
                let grown = paint_state.is_grown();
                paint_slider(
                    window,
                    bounds,
                    palette,
                    shown_value,
                    lo,
                    hi,
                    fill_kind,
                    quadratic,
                    level_shown,
                    fill,
                    grown,
                );
            },
        )
        .w_full()
        .h_full();

        let focused = enabled && focus.as_ref().is_some_and(|handle| handle.is_focused(window));
        let focus_edge: gpui::Hsla = if focused { palette.accent_text.into() } else { gpui::transparent_black() };
        // Рамка фокуса — оверлей на 2 px СНАРУЖИ зоны дорожки (как
        // `focus_ring` в egui: rect.expand(2) со штрихом наружу): зона
        // canvas при этом ровно зона дорожки — отступ 8 и высота 24 не
        // сдвигаются ни фокусом, ни отсутствием фокуса. Рамка присутствует
        // всегда и прозрачна без фокуса, чтобы геометрия не прыгала.
        let ring_inset = sizes::px(-sizes::FOCUS_RING_W);
        let track_area = div()
            .flex_1()
            .min_w(sizes::px(0.0))
            .h(sizes::px(H))
            .relative()
            .child(div().absolute().inset_0().child(draw))
            .child(
                div()
                    .absolute()
                    .top(ring_inset)
                    .left(ring_inset)
                    .right(ring_inset)
                    .bottom(ring_inset)
                    .rounded(sizes::px(sizes::RADIUS_CONTROL + sizes::FOCUS_RING_W))
                    .border_2()
                    .border_color(focus_edge),
            );

        let mut root = div()
            .id(id)
            .role(Role::Slider)
            .aria_label(name)
            .aria_min_numeric_value(f64::from(lo))
            .aria_max_numeric_value(f64::from(hi))
            .aria_numeric_value(aria_numeric(value, lo, hi))
            .aria_numeric_value_step(f64::from(step_eff));
        if let Some(label) = &text {
            root = root.aria_value(label.clone());
        }
        if enabled && let Some(handle) = &focus {
            root = root.focusable().track_focus(handle);
        }
        root = root.h(sizes::px(H)).flex().flex_row().items_center();
        root = match width {
            Some(w) => root.w(sizes::px(w)),
            None => root.w_full(),
        };
        root = root.child(track_area);
        if let Some(label) = &text {
            // Значение — по правому краю колонки, как глиф у `rect.right()` в egui:
            // при короткой строке («5%») она не прилипает к дорожке, а стоит
            // у правого края элемента; колонка при этом не уже 44 и не прыгает.
            let col_w = text_width(label, window).max(VALUE_COL_MIN_W);
            let value_col =
                div().flex_none().w(sizes::px(col_w)).ml(sizes::px(VALUE_GAP)).flex().flex_row().justify_end().child(
                    div()
                        .min_w(sizes::px(0.0))
                        .truncate()
                        .font(MONO.font())
                        .text_size(MONO.size_px())
                        .text_color(gpui::Hsla::from(palette.weak))
                        .child(label.clone()),
                );
            root = root.child(value_col);
        }

        if enabled {
            root = root.cursor_pointer();
            // Мышь: щелчок ставит значение и берёт фокус, перетаскивание и
            // отпускание идут одним ядром SliderState. Состояние переживает
            // перерисовки по on_change, поэтому драг непрерывен, а рост
            // ручки виден в стационаре; границы читаются из препеинта.
            let down_state = state.clone();
            let down_change = change.clone();
            let down_focus = focus.clone();
            root = root.on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, window, cx| {
                if let Some(handle) = &down_focus {
                    handle.focus(window, cx);
                }
                if let Some(new) = down_state.begin_drag(event.position.x.as_f32(), lo, hi, quadratic, step_eff) {
                    emit(&down_change, true, shown_value, new, window, cx);
                }
            });
            let move_state = state.clone();
            let move_change = change.clone();
            let move_notify = notify.clone();
            root = root.on_mouse_move(move |event: &MouseMoveEvent, window, cx| {
                let pressed = event.pressed_button == Some(MouseButton::Left);
                match move_state.drag_move(event.position.x.as_f32(), pressed, lo, hi, quadratic, step_eff) {
                    MoveOutcome::Value(new) => emit(&move_change, true, shown_value, new, window, cx),
                    MoveOutcome::DragEnded | MoveOutcome::HoverGrown => {
                        if let Some(notify_view) = &move_notify {
                            notify_view(cx);
                        }
                    }
                    MoveOutcome::Nothing => {}
                }
            });
            let up_state = state.clone();
            let up_notify = notify.clone();
            root = root.on_mouse_up(MouseButton::Left, move |_event: &MouseUpEvent, _window, cx| {
                if up_state.end_drag()
                    && let Some(notify_view) = &up_notify
                {
                    notify_view(cx);
                }
            });
            let exit_state = state.clone();
            let exit_notify = notify.clone();
            root = root.on_mouse_exit(move |_event: &gpui::MouseExitEvent, _window, cx| {
                if exit_state.exit()
                    && let Some(notify_view) = &exit_notify
                {
                    notify_view(cx);
                }
            });
            // Колесо: шаг на щелчок, страница под ползунком стоит.
            let wheel_change = change.clone();
            root = root.on_scroll(move |event: &gpui::ScrollEvent, window, cx| {
                let steps = wheel_steps(event.delta);
                if steps != 0 {
                    let new = snap_value(shown_value + steps as f32 * step_eff, lo, hi, step_eff);
                    emit(&wheel_change, true, shown_value, new, window, cx);
                    cx.stop_propagation();
                }
            });
            // Клавиши: стрелки — шаг, PageUp/PageDown — крупный, Home/End —
            // края; распространение глушится, фокус не уходит к соседям.
            let key_change = change.clone();
            root = root.on_key_down(move |event: &KeyDownEvent, window, cx| {
                if let Some(mv) = key_move(&event.keystroke.key) {
                    let new = apply_move(shown_value, lo, hi, step_eff, page_eff, mv);
                    emit(&key_change, true, shown_value, new, window, cx);
                    cx.stop_propagation();
                }
            });
            // Дерево доступности: Increment/Decrement — шаг, SetValue — сетка.
            let inc_change = change.clone();
            root = root.on_a11y_action(AccessibleAction::Increment, move |_data, window, cx| {
                let new = snap_value(shown_value + step_eff, lo, hi, step_eff);
                emit(&inc_change, true, shown_value, new, window, cx);
            });
            let dec_change = change.clone();
            root = root.on_a11y_action(AccessibleAction::Decrement, move |_data, window, cx| {
                let new = snap_value(shown_value - step_eff, lo, hi, step_eff);
                emit(&dec_change, true, shown_value, new, window, cx);
            });
            let set_change = change.clone();
            root = root.on_a11y_action(AccessibleAction::SetValue, move |data, window, cx| {
                let raw = match data {
                    Some(gpui::accesskit::ActionData::NumericValue(v)) => Some(*v as f32),
                    Some(gpui::accesskit::ActionData::Value(v)) => v.parse::<f32>().ok(),
                    _ => None,
                };
                if let Some(raw) = raw {
                    let new = snap_value(raw, lo, hi, step_eff);
                    emit(&set_change, true, shown_value, new, window, cx);
                }
            });
        }

        root.into_any_element()
    }
}

/// Роль текста значения — моноширинный 12.5 шкалы (`MONO`); имя нужно тестам
/// и присоединению значения из рендера одним местом.
#[allow(dead_code)]
fn value_text_role() -> TextRole {
    MONO
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{Lang, tr};
    use crate::palette::Accent;
    use gpui::ScrollDelta;

    fn palette_light() -> Palette {
        Palette::new(false, Accent::default())
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // константы набора, утверждение именно о значениях
    fn geometry_matches_anvil_ui() {
        assert_eq!(H, 24.0);
        assert_eq!(sizes::SLIDER_H, 24.0);
        assert_eq!(TRACK_H, 4.0);
        assert_eq!(TRACK_RADIUS, 2.0);
        assert_eq!(KNOB_D, 14.0, "круг радиуса 7");
        assert_eq!(KNOB_D_GROWN, 16.0, "под курсором радиус 8");
        assert_eq!(SIDE_INSET, 8.0);
        assert_eq!(VALUE_COL_MIN_W, 44.0);
        assert_eq!(VALUE_GAP, 10.0);
        assert_eq!(CENTER_MARK_W, 2.0);
        assert_eq!(CENTER_MARK_H, 12.0);
        assert_eq!(LEVEL_H, 2.0);
        assert_eq!(LEVEL_GAP, 2.0);
        assert_eq!(fill_origin(SliderFill::Start), 0.0);
        assert_eq!(fill_origin(SliderFill::Center), 0.5);
        assert_eq!(track_span(100.0, 216.0), (108.0, 200.0), "дорожка: +8 слева, −8 справа");
        assert_eq!(value_text_role().size, 12.5);
    }

    /// Значение справа — `weak` моноширинным: контраст к фонам покоя не
    /// ниже 4.5:1 во всех темах и акцентах (как пара палитры «значение
    /// ползунка» в общем тесте контраста).
    #[test]
    fn value_text_reads_on_resting_backgrounds() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for under in [p.bg, p.card, p.surface] {
                    let ratio = contrast(p.weak, under);
                    assert!(ratio >= 4.5, "значение / {} / dark {dark}: {ratio:.2}:1", accent.name);
                }
                // Графика: заливка отличается от дорожки и фона цветом; её
                // яркость у янтаря в светлой теме близка к фону (как в
                // egui-наборе, тестом не сторожим), а полоска уровня и текст
                // значения — accent_text/weak — держат контраст текста.
                assert_ne!(p.accent, p.border_strong);
                assert_ne!(p.accent, p.bg);
                assert_ne!(p.accent, p.card);
                assert!(contrast(p.accent_text, p.bg) >= 4.5, "уровень на фоне / {} / {dark}", accent.name);
                assert!(contrast(p.accent_text, p.card) >= 4.5, "уровень на карточке / {} / {dark}", accent.name);
                assert_eq!(fill_color(&p, false), p.accent);
                assert_eq!(fill_color(&p, true), p.faint, "приглушённый и недоступный — faint");
            }
        }
    }

    #[test]
    fn range_is_normalized_and_value_clamped() {
        assert_eq!(normalized_range(0.0..=1.0), (0.0, 1.0));
        assert_eq!(normalized_range(1.0..=0.0), (0.0, 1.0), "концы по возрастанию");
        assert_eq!(normalized_range((-1.0)..=1.0), (-1.0, 1.0));
        assert_eq!(clamped_value(0.5, 0.0, 1.0), 0.5);
        assert_eq!(clamped_value(-2.0, 0.0, 1.0), 0.0);
        assert_eq!(clamped_value(2.0, 0.0, 1.0), 1.0);
        assert_eq!(clamped_value(f32::NAN, 0.0, 1.0), 0.0, "NaN — в начало, не на дорожку");
        assert_eq!(aria_numeric(f32::NAN, 0.0, 1.0), 0.0);
        assert_eq!(aria_numeric(2.0, 0.0, 1.0), 1.0);
    }

    /// Сетка шага в f32: произведение шага на целое в общем случае не даёт
    /// бит-в-бит десятичный литерал (0.01 × 5 = 0.049999997) — тот же
    /// результат, что у формулы egui-набора; сравниваем с допуском 1e-6.
    fn assert_close(got: f32, want: f32, what: &str) {
        assert!((got - want).abs() <= 1e-6, "{what}: {got} против {want}");
    }

    #[test]
    fn step_and_page_defaults_match_anvil_ui() {
        assert_close(effective_step(0.0, 1.0, None), 0.01, "сотая диапазона");
        assert_eq!(effective_step(0.0, 1.0, Some(0.02)), 0.02);
        assert_close(effective_step(-1.0, 1.0, None), 0.02, "сотая диапазона −1..1");
        assert_close(effective_step(0.0, 1.0, Some(0.0)), 0.01, "нулевой шаг — запасной, не деление на ноль");
        assert_close(effective_step(0.0, 1.0, Some(f32::NAN)), 0.01, "NaN-шаг — запасной");
        assert_close(effective_page(0.01, None), 0.05, "пять шагов");
        assert_eq!(effective_page(0.01, Some(0.25)), 0.25);
        assert_eq!(effective_page(0.01, Some(0.0)), 0.0, "явный ноль — без крупного шага");
    }

    #[test]
    fn snap_sticks_to_the_grid_only_on_move() {
        assert_close(snap_value(0.456, 0.0, 1.0, 0.02), 0.46, "прилипание вверх");
        assert_close(snap_value(0.454, 0.0, 1.0, 0.02), 0.46, "прилипание вниз");
        assert_eq!(snap_value(-1.0, -1.0, 1.0, 0.02), -1.0);
        assert_eq!(snap_value(9.0, 0.0, 1.0, 0.02), 1.0, "за края не выходит");
        assert_close(snap_value(0.5, 0.0, 1.0, 0.3), 0.6, "сетка от начала диапазона");
        assert_eq!(snap_value(0.5, 2.0, 2.0, 0.1), 2.0, "вырожденный диапазон — его конец");
        // Фокус значение не трогает: рендер только показывает clamped_value.
        assert_eq!(clamped_value(0.456, 0.0, 1.0), 0.456, "без движения сетка не применяется");
    }

    #[test]
    fn position_maps_through_the_track_inset() {
        // Зона 100..316 (ширина 216): дорожка 108..308.
        assert_eq!(value_at_position(108.0, 100.0, 216.0, 0.0, 1.0, false, 0.01), 0.0);
        assert_eq!(value_at_position(308.0, 100.0, 216.0, 0.0, 1.0, false, 0.01), 1.0);
        assert_eq!(value_at_position(208.0, 100.0, 216.0, 0.0, 1.0, false, 0.01), 0.5);
        assert_eq!(value_at_position(0.0, 100.0, 216.0, 0.0, 1.0, false, 0.01), 0.0, "левее зоны — начало");
        assert_eq!(value_at_position(9999.0, 100.0, 216.0, 0.0, 1.0, false, 0.01), 1.0, "правее — конец");
        assert_eq!(value_at_position(208.0, 100.0, 216.0, -1.0, 1.0, false, 0.01), 0.0, "середина −1..1 — ноль");
    }

    #[test]
    fn quadratic_share_is_square_root_and_back() {
        // Середина дорожки на квадратичной шкале — четверть значения.
        assert_eq!(share_of(0.25, 0.0, 1.0, true), 0.5);
        assert_eq!(share_of(1.0, 0.0, 1.0, true), 1.0);
        assert_eq!(share_of(0.0, 0.0, 1.0, true), 0.0);
        assert_eq!(value_at_share(0.5, 0.0, 1.0, true, 0.01), 0.25);
        assert_eq!(value_at_share(2.0, 0.0, 1.0, true, 0.01), 1.0, "доля зажата");
        // Линейная шкала — тождество по доле.
        assert_eq!(share_of(0.4, 0.0, 1.0, false), 0.4);
        assert_eq!(fraction_of(0.4, 0.0, 1.0), 0.4);
        assert_eq!(fraction_of(5.0, 0.0, 1.0), 1.0);
    }

    #[test]
    fn keys_step_page_home_end_like_anvil_ui() {
        assert_eq!(key_move("right"), Some(KeyMove::Step(1)));
        assert_eq!(key_move("arrowright"), Some(KeyMove::Step(1)));
        assert_eq!(key_move("up"), Some(KeyMove::Step(1)));
        assert_eq!(key_move("arrowup"), Some(KeyMove::Step(1)));
        assert_eq!(key_move("left"), Some(KeyMove::Step(-1)));
        assert_eq!(key_move("arrowleft"), Some(KeyMove::Step(-1)));
        assert_eq!(key_move("down"), Some(KeyMove::Step(-1)));
        assert_eq!(key_move("arrowdown"), Some(KeyMove::Step(-1)));
        assert_eq!(key_move("pageup"), Some(KeyMove::Page(1)));
        assert_eq!(key_move("pagedown"), Some(KeyMove::Page(-1)));
        assert_eq!(key_move("home"), Some(KeyMove::Home));
        assert_eq!(key_move("end"), Some(KeyMove::End));
        assert_eq!(key_move("tab"), None, "Tab ползунок не перехватывает");
        assert_eq!(key_move("a"), None);

        let (lo, hi, step, page) = (0.0, 1.0, 0.02, 0.1);
        assert_close(apply_move(0.5, lo, hi, step, page, KeyMove::Step(1)), 0.52, "шаг вперёд");
        assert_close(apply_move(0.5, lo, hi, step, page, KeyMove::Step(-1)), 0.48, "шаг назад");
        assert_close(apply_move(0.5, lo, hi, step, page, KeyMove::Page(1)), 0.6, "крупный вперёд");
        assert_close(apply_move(0.5, lo, hi, step, page, KeyMove::Page(-1)), 0.4, "крупный назад");
        assert_eq!(apply_move(0.5, lo, hi, step, page, KeyMove::Home), 0.0);
        assert_eq!(apply_move(0.5, lo, hi, step, page, KeyMove::End), 1.0);
        assert_eq!(apply_move(0.99, lo, hi, step, page, KeyMove::Step(1)), 1.0, "у края стоит");
        assert_close(apply_move(0.5, lo, hi, step, page, KeyMove::Page(1)), 0.6, "крупный вперёд, повторно");
    }

    #[test]
    fn wheel_steps_match_notches() {
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, 1.0))), 1);
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, -1.0))), -1);
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, 3.0))), 3);
        assert_eq!(wheel_steps(ScrollDelta::Lines(point(0.0, 0.0))), 0);
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(49.0)))), 1, "меньше щелчка — один шаг");
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(120.0)))), 2);
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(-75.0)))), -2);
        assert_eq!(wheel_steps(ScrollDelta::Pixels(point(px(0.0), px(0.0)))), 0);
    }

    #[test]
    fn emit_fires_once_per_change_and_never_when_disabled() {
        assert!(should_emit(true, true, 0.5, 0.52));
        assert!(!should_emit(true, true, 0.5, 0.5), "то же значение после сетки не зовёт");
        assert!(!should_emit(false, true, 0.5, 0.52), "отключённый не слушает каналы");
        assert!(!should_emit(true, false, 0.5, 0.52), "без обработчика слать некуда");
        assert!(!should_emit(false, false, 0.5, 0.52));
        assert!(!should_emit(true, true, 0.5, f32::NAN), "NaN не уходит в вид");
    }

    /// Зона дорожки стенда: 100..316, дорожка 108..308 (те же числа, что в
    /// position_maps_through_the_track_inset).
    fn area_bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(100.0), px(0.0)), gpui::size(px(216.0), px(24.0)))
    }

    /// P1-1: состояние клонируется между кадрами как общая ручка — драг,
    /// начатый на одном клоне, продолжается на следующем кадре (другой клон
    /// того же состояния вида), а не сбрасывается перерисовкой по on_change.
    #[test]
    fn state_clone_shares_drag_and_bounds_across_frames() {
        let state = SliderState::new();
        state.set_bounds(area_bounds());
        let frame_next = state.clone();

        // Кадр щелчка: драг начат, значение по месту щелчка.
        let down = frame_next.begin_drag(108.0, 0.0, 1.0, false, 0.01).expect("границы есть");
        assert_close(down, 0.0, "щелчок в начало дорожки");
        assert!(state.is_dragging(), "оригинал видит драг клона");
        assert!(state.is_grown());

        // Следующий кадр (другой клон): движение с зажатой кнопкой продолжает.
        let mid = frame_next.drag_move(208.0, true, 0.0, 1.0, false, 0.01);
        assert_eq!(mid, MoveOutcome::Value(0.5));
        let end = state.drag_move(308.0, true, 0.0, 1.0, false, 0.01);
        assert_eq!(end, MoveOutcome::Value(1.0));
        assert!(state.is_grown(), "ручка увеличена весь драг");

        // Отпускание: рост снят у обоих клонов.
        assert!(state.end_drag());
        assert!(!frame_next.is_dragging() && !frame_next.is_grown());
        assert!(!state.end_drag(), "повторное отпускание роста не возвращает");
    }

    /// Драг выводится из pressed_button события: даже если кадр со щелчком
    /// потерян, движение с зажатой кнопкой само начинает перетаскивание.
    #[test]
    fn drag_is_derived_from_pressed_button() {
        let state = SliderState::new();
        state.set_bounds(area_bounds());
        assert!(!state.is_dragging());
        assert_eq!(state.drag_move(208.0, true, 0.0, 1.0, false, 0.01), MoveOutcome::Value(0.5));
        assert!(state.is_dragging());
        // Отпустили вне элемента: движение без кнопки прекращает драг.
        assert_eq!(state.drag_move(208.0, false, 0.0, 1.0, false, 0.01), MoveOutcome::DragEnded);
        assert!(!state.is_dragging() && !state.is_grown());
    }

    #[test]
    fn hover_grows_knob_and_exit_clears_without_killing_drag() {
        let state = SliderState::new();
        state.set_bounds(area_bounds());
        assert_eq!(state.drag_move(150.0, false, 0.0, 1.0, false, 0.01), MoveOutcome::HoverGrown);
        assert!(state.is_hovered() && state.is_grown());
        assert_eq!(state.drag_move(160.0, false, 0.0, 1.0, false, 0.01), MoveOutcome::Nothing, "hover уже включён");
        assert!(state.exit(), "уход снимает рост");
        assert!(!state.is_grown());

        // Во время драга уход курсора рост не снимает.
        let _ = state.begin_drag(150.0, 0.0, 1.0, false, 0.01);
        assert!(!state.exit(), "драг продолжается за краем");
        assert!(state.is_grown());
        assert!(state.end_drag());
        assert!(!state.exit(), "после отпускания снимать нечего");
    }

    #[test]
    fn state_value_at_uses_bounds_and_quadratic() {
        let state = SliderState::new();
        assert_eq!(state.value_at(208.0, 0.0, 1.0, false, 0.01), None, "до препеинта границ нет");
        state.set_bounds(area_bounds());
        assert_close(state.value_at(208.0, 0.0, 1.0, true, 0.01).unwrap(), 0.25, "середина квадратичной — четверть");
        assert_close(state.value_at(208.0, -1.0, 1.0, false, 0.02).unwrap(), 0.0, "середина −1..1 — ноль");
    }

    #[test]
    fn constructors_keep_id_name_range_and_palette() {
        let light = palette_light();
        let slider = Slider::new(light, "volume", tr(Lang::Ru, "Громкость"), 0.45, 0.0..=1.0)
            .step(0.02)
            .text("45%")
            .width(260.0);
        assert_eq!(slider.element_id(), ElementId::from("volume"));
        assert_eq!(&*slider.accessible_name(), "Громкость");
        assert_eq!(slider.value, 0.45);
        assert!(!slider.palette.dark, "палитра конструктора — переданная светлая, не запасная тёмная");
        assert_eq!(slider.width, Some(260.0));

        let en = Slider::new(light, "volume", tr(Lang::En, "Громкость"), 0.45, 0.0..=1.0);
        assert_eq!(&*en.accessible_name(), "Volume", "имя приходит из словаря набора тем же путём");

        let list =
            Slider::at(light, ElementId::named_usize("chapter-volume", 2), format!("Глава {}", 2), 0.5, 0.0..=1.0);
        assert_eq!(list.element_id(), ElementId::named_usize("chapter-volume", 2));
        assert_eq!(&*list.accessible_name(), "Глава 2");

        let centered = Slider::new(light, "balance", "Баланс", 0.0, -1.0..=1.0).center();
        assert_eq!(centered.fill, SliderFill::Center);
        assert_eq!(fill_origin(centered.fill), 0.5);
    }

    #[test]
    #[should_panic(expected = "ползунок без имени для диктора")]
    fn empty_name_in_at_panics_in_release_too() {
        let _ = Slider::at(palette_light(), ElementId::named_usize("bad-slider", 0), "", 0.5, 0.0..=1.0);
    }
}
