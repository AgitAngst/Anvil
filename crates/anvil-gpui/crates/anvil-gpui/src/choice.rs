//! Вкладки и сегментированный выбор: выбранное состояние (визуально и в дереве
//! доступности), стрелки и Home/End с пропуском отключённых, обязательные
//! имена группы и каждого варианта, отключённые варианты и активация ровно
//! один раз на выбор — мышью, Enter/Space, стрелками и Invoke.
//!
//! Числа и цвета — те же, что у `segmented`/`segmented_full`/`tabs` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`, `paint_segments` и `tabs`) и в
//! `docs/STYLE.md`: сегмент высотой 30 в дорожке `raised` с рамкой `border`
//! (радиус 7, сегменты внутри с отступом 2 и радиусом 5), выбранный — подложка
//! `card` с рамкой `border_strong`, текст обычный 13 (`weak` у невыбранного,
//! `text` у выбранного, `faint` у отключённого); вкладки высотой 32, зазор 18,
//! выбранная — полужирный 14 `text` с полоской `accent` 2 px снизу поверх линии
//! `border`, невыбранная — `weak`. Рамка фокуса — 2 px `accent_text`
//! ([`sizes::FOCUS_RING_W`]), как у кнопок набора.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): имя группы и имя каждого
//! варианта — обязательные аргументы, роль и состояния ставит конструктор при
//! отрисовке: группа вкладок — `TabList`, вкладка — `Tab`, группа сегментов —
//! `RadioGroup`, сегмент — `RadioButton`; у каждого варианта — `aria_label` с
//! именем. Состояние выбранного у ролей разное, и это маппинг AccessKit на
//! платформу (проверено по `accesskit_windows` 0.34, `node.rs`): для
//! `RadioButton` UIA `SelectionItem.IsSelected` выставляется только из
//! `toggled` (aria-checked: True/False), а `aria_selected` игнорируется; для
//! `Tab` — наоборот, из `aria_selected`. Поэтому сегмент ставит
//! `aria_toggled(True/False)`, вкладка — `aria_selected(bool)`.
//! Подпись на экране по умолчанию совпадает с именем,
//! но задаётся отдельно (`.label(...)`) и никогда в имя не выводится.
//!
//! Палитра — обязательный аргумент конструктора, как у [`crate::buttons::Button`]:
//! без неё выбор не собирается, тёмной подстановки нет. Состояние набора не
//! хранит (`docs/GPUI-KIT.md` §3.3): выбранное значение приходит аргументом,
//! обработчик только сообщает новое — ставит его программа.
//!
//! Клавиатура: Enter/Space на сфокусированном варианте даёт ровно одну
//! активацию — клик синтезирует сам GPUI на отпускании клавиши, собственного
//! обработчика Enter/Space здесь нет (проверено живым стендом кнопок).
//! Стрелки (→/↓ — следующий включённый, ←/↑ — предыдущий, по кругу, через
//! отключённые; Home/End — первый/последний включённый) двигают фокус и сразу
//! выбирают вариант. Мышь, Enter/Space, стрелки и Invoke из дерева ходят в
//! одно ядро с одним условием: вариант включён и ещё не выбран — повторный
//! выбор того же варианта события не даёт, как `if r.clicked() && !selected`
//! в `anvil-ui`. Отключённый вариант не получает фокус, курсор-руку и
//! обработчики; узел с ролью, именем и состоянием в дереве остаётся.
//!
//! Ручки фокуса ([`crate::a11y::tab_stop_handle`]) передаются вектором по числу
//! вариантов и лежат в состоянии вида программы; включённый вариант без ручки —
//! ошибка в отладочной сборке. Обработчик ставится через обёртку над
//! `WeakEntity` (`docs/GPUI-KIT.md` §3.2): вид в ядро напрямую не попадает.
//!
//! Ползунок выбранного сегмента и полоска вкладок едут к новому варианту за
//! ступень [`crate::motion::LAYOUT`] (200 мс, кривая `Out`, как `motion.value`
//! в egui-наборе): геометрия считается из замеренных подписей, предыдущая —
//! в состоянии элемента (`use_keyed_state`), чтобы кадры в покое не просились.
//! При «меньше движения» анимация не навешивается вовсе — выбор мгновенный;
//! сам GPUI одноразовые анимации при reduced motion тоже доводит до конца без
//! кадров. Ползунок рисуется отдельным слоем под сегментами; без известной
//! ширины (`full` без `.available_width(..)`) он не ездит — выбранный сегмент
//! подсвечен как раньше.
//!
//! `segmented_full`: поровну на всю ширину; самой длинной подписи не хватает
//! доли (`widest + 16 > (width − 4) / count`, как в egui) — варианты встают
//! столбиком по 26 полной шириной, подпись у левого края. Ширину задаёт
//! вызывающий `.available_width(px)`: у `RenderOnce` доступной ширины родителя
//! при отрисовке нет.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod choice;
//! pub use choice::{Segmented, SegmentedOption, TabOption, Tabs};
//!
//! // тема: сегменты «Светлая/Тёмная»
//! Segmented::new(
//!     palette, "theme", tr(lang, "Тема"),
//!     vec![
//!         SegmentedOption::new(ThemeChoice::Light, tr(lang, "Светлая")),
//!         SegmentedOption::new(ThemeChoice::Dark, tr(lang, "Тёмная")),
//!     ],
//!     self.choice,
//! )
//! .focus_handles(vec![self.focus_light.clone(), self.focus_dark.clone()])
//! .on_change(cx, |this, value, _window, cx| this.set_theme(value, cx))
//!
//! // вкладки страницы предмета, вторая отключена:
//! Tabs::new(
//!     palette, "item-tabs", tr(lang, "Разделы предмета"),
//!     vec![
//!         TabOption::new(tr(lang, "Обзор")),
//!         TabOption::new(tr(lang, "Журнал")).disabled(true),
//!     ],
//!     self.tab,
//! )
//! .focus_handles(vec![self.focus_tab0.clone(), self.focus_tab1.clone()])
//! .on_select(cx, |this, index, _window, cx| this.set_tab(index, cx))
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::accesskit::Toggled;
use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnimationExt, App, Context, ElementId, Entity, FocusHandle, KeyDownEvent, Rgba, Role,
    SharedString, Stateful, TextRun, Window, div,
};

use crate::icons::Icon;
use crate::motion::{Curve, Motion};
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, NOTE, Role as TextRole};

/// Отступ сегмента от края дорожки, px (сегмент в egui — `rect` минус 2 сверху и снизу).
const TRACK_PAD: f32 = 2.0;
/// Скругление дорожки сегментов, px (`radius::CONTROL + 1` в `anvil-ui`).
const TRACK_RADIUS: f32 = sizes::RADIUS_CONTROL + 1.0;
/// Скругление сегмента внутри дорожки, px (`radius::CONTROL - 1` в `anvil-ui`).
const SEGMENT_RADIUS: f32 = sizes::RADIUS_CONTROL - 1.0;
/// Зазор между вкладками, px (`item_spacing.x = 18.0` в `tabs` у `anvil-ui`).
const TAB_GAP: f32 = 18.0;
/// Зазор между значком сегмента и подписью, px (`segment_content` в `anvil-ui`
/// отводит значку 21 при сетке 16: 16 + 5 зазора).
const ICON_GAP: f32 = 5.0;
/// Сколько места в содержимом сегмента занимает значок с зазором, px (21 в egui).
const ICON_CONTENT: f32 = 21.0;
/// Боковые поля сегмента, px (ширина сегмента — содержимое + 20 в egui).
const SEGMENT_PAD_X: f32 = 10.0;
/// Предыдущая геометрия ползунка/полоски в состоянии элемента: сдвиг ключа
/// `use_keyed_state`, чтобы не столкнуться с id сегментов (0..len).
const PREV_KEY_SEGMENT: usize = usize::MAX - 1;
/// То же для вкладок.
const PREV_KEY_TABS: usize = usize::MAX - 2;
/// Размер значка в сегменте, px (`ICON_IN_CONTROL`).
const SEGMENT_ICON: f32 = sizes::ICON_IN_CONTROL;

/// Прозрачный цвет: подложка невыбранного сегмента и полоса невыбранной вкладки.
const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// Единое ядро выбора: получает индекс выбранного варианта. Все каналы
/// (мышь, Enter/Space через синтезированный GPUI клик, стрелки, Invoke) идут
/// сюда через [`fire`], поэтому двойной активации быть не может.
type Core = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Один вариант выбора как он рисуется: подпись, имя для диктора, значок
/// (только у сегментов) и отключённость. Значение (`T` у сегментов, индекс у
/// вкладок) снаружи, в ядре отрисовки его нет.
#[derive(Debug, Clone, PartialEq)]
struct Item {
    label: SharedString,
    name: SharedString,
    icon: Option<Icon>,
    disabled: bool,
}

/// Вариант сегментированного выбора. Имя для диктора — обязательный аргумент;
/// подпись по умолчанию совпадает с ним.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentedOption<T> {
    value: T,
    label: SharedString,
    name: SharedString,
    icon: Option<Icon>,
    disabled: bool,
}

impl<T> SegmentedOption<T> {
    /// Вариант со значением `value` и именем `name` для диктора.
    pub fn new(value: T, name: impl Into<SharedString>) -> SegmentedOption<T> {
        let name: SharedString = name.into();
        SegmentedOption { value, label: name.clone(), name, icon: None, disabled: false }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> SegmentedOption<T> {
        self.label = label.into();
        self
    }

    /// Значок слева от подписи (сетка 16, как в `anvil-ui`).
    pub fn icon(mut self, icon: Icon) -> SegmentedOption<T> {
        self.icon = Some(icon);
        self
    }

    /// Отключённый вариант: виден (`faint`), но не фокусируется и не выбирается.
    pub fn disabled(mut self, disabled: bool) -> SegmentedOption<T> {
        self.disabled = disabled;
        self
    }
}

/// Вариант вкладки. Имя для диктора — обязательный аргумент; подпись по
/// умолчанию совпадает с ним.
#[derive(Debug, Clone, PartialEq)]
pub struct TabOption {
    label: SharedString,
    name: SharedString,
    disabled: bool,
}

impl TabOption {
    /// Вкладка с именем `name` для диктора.
    pub fn new(name: impl Into<SharedString>) -> TabOption {
        let name: SharedString = name.into();
        TabOption { label: name.clone(), name, disabled: false }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> TabOption {
        self.label = label.into();
        self
    }

    /// Отключённая вкладка: видна (`faint`), но не фокусируется и не выбирается.
    pub fn disabled(mut self, disabled: bool) -> TabOption {
        self.disabled = disabled;
        self
    }
}

/// Общее ядро группы выбора: палитра, семантика группы, варианты, выбранный
/// индекс, ручки фокуса и ядро выбора. Различаются только отрисовкой и ролью.
struct Group {
    palette: Palette,
    id: &'static str,
    name: &'static str,
    items: Vec<Item>,
    selected: Option<usize>,
    handles: Vec<FocusHandle>,
    core: Option<Core>,
    /// Доступная ширина группы сегментов от вызывающего (`segmented_full`:
    /// по ней решается столбик); `None` — ширина родителя неизвестна.
    available_width: Option<f32>,
}

impl Group {
    fn new(palette: Palette, id: &'static str, name: &'static str, items: Vec<Item>, selected: Option<usize>) -> Group {
        debug_assert!(!name.is_empty(), "группа выбора без имени для диктора: {id}");
        Group { palette, id, name, items, selected, handles: Vec::new(), core: None, available_width: None }
    }

    /// Флаги отключённости по вариантам — вход чистой логики стрелок и выбора.
    fn flags(&self) -> Rc<Vec<bool>> {
        Rc::new(self.items.iter().map(|item| item.disabled).collect())
    }
}

/// Индекс выбранного значения среди `values` или `None`, если его там нет.
fn selected_index<T: PartialEq>(values: &[T], selected: &T) -> Option<usize> {
    values.iter().position(|value| value == selected)
}

/// Куда ведёт клавиша: следующий/предыдущий включённый вариант или край.
/// Enter/Space сюда нет сознательно: их клик синтезирует GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Next,
    Prev,
    First,
    Last,
}

/// Направление по имени клавиши GPUI (`right`/`left`/`up`/`down` — так их
/// называет платформа Windows; формы со стрелкой вперёд принимаем тоже).
fn key_direction(key: &str) -> Option<Direction> {
    match key {
        "right" | "arrowright" | "down" | "arrowdown" => Some(Direction::Next),
        "left" | "arrowleft" | "up" | "arrowup" => Some(Direction::Prev),
        "home" => Some(Direction::First),
        "end" => Some(Direction::Last),
        _ => None,
    }
}

/// Следующий/предыдущий включённый вариант от `from` по кругу, пропуская
/// отключённые. `from` вне диапазона — первый/последний включённый.
/// `None` — включённых нет.
fn step(flags: &[bool], from: usize, forward: bool) -> Option<usize> {
    let len = flags.len();
    if len == 0 || flags.iter().all(|disabled| *disabled) {
        return None;
    }
    if from >= len {
        return edge(flags, forward);
    }
    for distance in 1..=len {
        let index = if forward { (from + distance) % len } else { (from + len - distance % len) % len };
        if !flags[index] {
            return Some(index);
        }
    }
    None
}

/// Первый (или последний) включённый вариант. `None` — включённых нет.
fn edge(flags: &[bool], first: bool) -> Option<usize> {
    if first { flags.iter().position(|disabled| !disabled) } else { flags.iter().rposition(|disabled| !disabled) }
}

/// Цель по направлению: следующий/предыдущий от сфокусированного `from` или край.
fn arrow_target(flags: &[bool], from: usize, direction: Direction) -> Option<usize> {
    match direction {
        Direction::Next => step(flags, from, true),
        Direction::Prev => step(flags, from, false),
        Direction::First => edge(flags, true),
        Direction::Last => edge(flags, false),
    }
}

/// Сработает ли выбор варианта `index`: он существует, включён и ещё не
/// выбран. Один предикат на все каналы (мышь, Enter/Space, стрелки, Invoke).
fn activation_target(flags: &[bool], selected: Option<usize>, index: usize) -> Option<usize> {
    if index < flags.len() && !flags[index] && selected != Some(index) { Some(index) } else { None }
}

/// Позвать ядро выбора, только если вариант ещё не выбран и включён.
fn fire(core: &Core, flags: &[bool], selected: Option<usize>, index: usize, window: &mut Window, cx: &mut App) {
    if let Some(index) = activation_target(flags, selected, index) {
        core(index, window, cx);
    }
}

/// Обёртка над слабой ссылкой на вид программы (`docs/GPUI-KIT.md` §3.2):
/// ядро получает индекс, в обработчик уходит значение `values[index]`.
fn view_core<V, T>(
    cx: &Context<V>,
    values: Vec<T>,
    handler: impl FnMut(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> Core
where
    V: 'static,
    T: Copy + 'static,
{
    let handler = Rc::new(RefCell::new(handler));
    let view = cx.entity().downgrade();
    Rc::new(move |index, window, cx| {
        let Some(value) = values.get(index).copied() else { return };
        let handler = Rc::clone(&handler);
        let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, value, window, cx));
    })
}

/// Состояние выбранного сегмента для дерева: `RadioButton` на Windows читает
/// только `toggled` (aria-checked) — см. шапку модуля. У вкладок своё:
/// `aria_selected`, его ставит рендер вкладок напрямую.
fn segment_toggled(selected: bool) -> Toggled {
    Toggled::from(selected)
}

/// Прямоугольник ползунка/полоски в координатах дорожки или ряда вкладок.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SlideRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Геометрия между предыдущей и текущей по доле `t` (кривая — в `Animation`).
fn slide_rect(from: SlideRect, to: SlideRect, t: f32) -> SlideRect {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    SlideRect { x: lerp(from.x, to.x), y: lerp(from.y, to.y), w: lerp(from.w, to.w), h: lerp(from.h, to.h) }
}

/// Ширины сегментов по содержимому: подпись (со значком 21) + поля 10 и 10.
fn segment_widths(contents: &[f32]) -> Vec<f32> {
    contents.iter().map(|content| content + SEGMENT_PAD_X * 2.0).collect()
}

/// Геометрия сегментов в ряд от левого края дорожки.
fn row_rects(widths: &[f32], height: f32) -> Vec<SlideRect> {
    let mut rects = Vec::with_capacity(widths.len());
    let mut x = TRACK_PAD;
    for width in widths {
        rects.push(SlideRect { x, y: TRACK_PAD, w: *width, h: height });
        x += *width;
    }
    rects
}

/// Геометрия сегментов поровну на всю ширину: доля `(available − 4) / count`.
fn full_row_rects(available: f32, count: usize, height: f32) -> Vec<SlideRect> {
    if count == 0 {
        return Vec::new();
    }
    let each = (available - TRACK_PAD * 2.0) / count as f32;
    row_rects(&vec![each; count], height)
}

/// Геометрия столбика `segmented_full`: полная ширина минус поля, по 26 вниз.
fn stacked_rects(available: f32, count: usize) -> Vec<SlideRect> {
    (0..count)
        .map(|i| SlideRect {
            x: TRACK_PAD,
            y: TRACK_PAD + i as f32 * sizes::SEGMENT_STACKED_H,
            w: (available - TRACK_PAD * 2.0).max(0.0),
            h: sizes::SEGMENT_STACKED_H,
        })
        .collect()
}

/// Геометрия полосок вкладок: ширина подписи, зазор 18, полоска 2 снизу.
fn tab_rects(widths: &[f32]) -> Vec<SlideRect> {
    let mut rects = Vec::with_capacity(widths.len());
    let mut x = 0.0;
    for width in widths {
        rects.push(SlideRect { x, y: sizes::TABS_H - 2.0, w: *width, h: 2.0 });
        x += *width + TAB_GAP;
    }
    rects
}

/// Столбик ли это: условие `segmented_full` из `anvil-ui` — самой длинной
/// подписи нужно хотя бы по 8 px с боков внутри её доли.
fn stacks_full(available: f32, contents: &[f32]) -> bool {
    if contents.is_empty() {
        return false;
    }
    let each = (available - TRACK_PAD * 2.0) / contents.len() as f32;
    let widest = contents.iter().copied().fold(0.0f32, f32::max);
    widest + 16.0 > each
}

/// Замеченная ширина подписи ролью `role` (GPUI кэширует лейауты строк).
fn text_width(window: &Window, text: &SharedString, role: TextRole) -> f32 {
    let run = TextRun { len: text.len(), font: role.font(), ..Default::default() };
    let line = window.text_system().shape_line(text.clone(), role.size_px(), &[run], None);
    f32::from(line.width)
}

/// Содержимое сегмента, как `segment_content` в `anvil-ui`: ширина подписи
/// шрифтом 13, со значком — плюс 21.
fn segment_content(window: &Window, item: &Item) -> f32 {
    text_width(window, &item.label, NOTE) + if item.icon.is_some() { ICON_CONTENT } else { 0.0 }
}

/// Полёт ползунка в состоянии элемента группы: откуда и куда летит, где
/// фактически показан в последнем кадре анимации (`shown` правит замыкание
/// анимации на каждый `delta`) и какой вариант выбран. `from == to` —
/// устоявшееся положение.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ThumbFlight {
    from: SlideRect,
    to: SlideRect,
    shown: SlideRect,
    selected: Option<usize>,
}

type PrevSlot = Rc<RefCell<Option<ThumbFlight>>>;

fn settled(rect: SlideRect, selected: Option<usize>) -> ThumbFlight {
    ThumbFlight { from: rect, to: rect, shown: rect, selected }
}

/// Геометрия, с которой ползунок должен лететь к `current` в этом кадре.
/// Слот ведёт полёт, а не последнее значение: замена слота текущей геометрией
/// в первом кадре полёта обрывала бы анимацию на втором кадре. Правила:
/// - выбор тот же, цель та же — полёт продолжается от его начала каждый кадр
///   (GPUI доводит анимацию по её id до `delta = 1`), устоявшись — без анимации;
/// - выбор сменился mid-flight — новый полёт стартует от фактически показанной
///   позиции (`shown` последнего кадра анимации), движение не прерывается
///   прыжком к прежней цели;
/// - выбор тот же, геометрия другая (resize, ряд↔столбик, другой язык) —
///   анимации нет, устаревший полёт сбрасывается в новую геометрию;
/// - reduced motion — без полёта: положение сразу целевое и устоявшееся.
fn take_prev(
    slot: &mut Option<ThumbFlight>,
    current: Option<SlideRect>,
    selected: Option<usize>,
    reduced: bool,
) -> Option<SlideRect> {
    let Some(current) = current else {
        *slot = None;
        return None;
    };
    if reduced {
        *slot = Some(settled(current, selected));
        return None;
    }
    match *slot {
        Some(flight) if flight.selected == selected => {
            if flight.to == current {
                if flight.from == current { None } else { Some(flight.from) }
            } else {
                *slot = Some(settled(current, selected));
                None
            }
        }
        Some(flight) => {
            *slot = Some(ThumbFlight { from: flight.shown, to: current, shown: flight.shown, selected });
            Some(flight.shown)
        }
        None => {
            *slot = Some(settled(current, selected));
            None
        }
    }
}

/// Предыдущая геометрия группы из `use_keyed_state` (живёт между кадрами,
/// пока группа рисуется; уведомлений не шлёт — слот правится изнутри).
/// Возвращает начало полёта и сам слот: замыкание анимации пишет в него
/// фактически показанную геометрию на каждый кадр.
fn prev_geometry(
    window: &mut Window,
    cx: &mut App,
    key: ElementId,
    current: Option<SlideRect>,
    selected: Option<usize>,
    reduced: bool,
) -> (Option<SlideRect>, PrevSlot) {
    let state: Entity<PrevSlot> = window.use_keyed_state(key, cx, |_, _| Rc::new(RefCell::new(None)));
    let cell = state.read(cx).clone();
    let from = {
        let mut slot = cell.borrow_mut();
        take_prev(&mut slot, current, selected, reduced)
    };
    (from, cell)
}

/// Цвета сегмента в покое. `fill = None` — прозрачный (сама дорожка `raised`
/// под ним). Отключённый выбранный сохраняет подложку и рамку, текст тихий.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SegmentStyle {
    fill: Option<Rgba>,
    border: Rgba,
    fg: Rgba,
}

fn segment_style(p: &Palette, selected: bool, disabled: bool) -> SegmentStyle {
    if disabled {
        return if selected {
            SegmentStyle { fill: Some(p.card), border: p.border_strong, fg: p.faint }
        } else {
            SegmentStyle { fill: None, border: TRANSPARENT, fg: p.faint }
        };
    }
    if selected {
        SegmentStyle { fill: Some(p.card), border: p.border_strong, fg: p.text }
    } else {
        SegmentStyle { fill: None, border: TRANSPARENT, fg: p.weak }
    }
}

/// Цвета вкладки в покое и её роль текста. `bar = None` — прозрачная полоска
/// той же толщины, ряд не прыгает при смене вкладки.
#[derive(Debug, Clone, Copy, PartialEq)]
struct TabStyle {
    bar: Rgba,
    fg: Rgba,
    semibold: bool,
}

fn tab_style(p: &Palette, selected: bool, disabled: bool) -> TabStyle {
    let fg = if disabled {
        p.faint
    } else if selected {
        p.text
    } else {
        p.weak
    };
    TabStyle { bar: if selected { p.accent } else { TRANSPARENT }, fg, semibold: selected }
}

/// Цвет GPUI из канала палитры (как `col` у кнопок).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Сегментированный выбор: один из 2–4 коротких вариантов, видимых сразу
/// (`segmented` в гиде; для пяти и больше — `select`, он следующим этапом).
/// Ручки фокуса и общий обработчик — через `.focus_handles(...)` и
/// `.on_change(...)`; без обработчика выбор не сработает ни по одному каналу.
#[derive(gpui::IntoElement)]
pub struct Segmented<T: 'static> {
    group: Group,
    values: Vec<T>,
    full: bool,
}

impl<T> Segmented<T>
where
    T: PartialEq + Copy + 'static,
{
    /// Группа с именем `name` для диктора и обязательной палитрой. Ширина
    /// сегмента — по подписи; поровну на всю ширину — `.full(true)`.
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        options: Vec<SegmentedOption<T>>,
        selected: T,
    ) -> Segmented<T> {
        let values: Vec<T> = options.iter().map(|option| option.value).collect();
        let selected = selected_index(&values, &selected);
        let items = options
            .into_iter()
            .map(|option| Item { label: option.label, name: option.name, icon: option.icon, disabled: option.disabled })
            .collect();
        Segmented { group: Group::new(palette, id, name, items, selected), values, full: false }
    }

    /// Сегменты поровну на всю доступную ширину (`segmented_full` в `anvil-ui`).
    pub fn full(mut self, full: bool) -> Segmented<T> {
        self.full = full;
        self
    }

    /// Доступная ширина группы, px: по ней `full` решает столбик и едет
    /// ползунок. Без неё родительскую ширину при отрисовке не узнать — ряд
    /// остаётся поровну растянутым без столбика и без анимации ползунка.
    pub fn available_width(mut self, px: f32) -> Segmented<T> {
        self.group.available_width = Some(px.max(0.0));
        self
    }

    /// Ручка фокуса на каждый вариант, по числу вариантов (`tab_stop_handle` из
    /// состояния вида). У отключённого ручка не используется.
    pub fn focus_handles(mut self, handles: Vec<FocusHandle>) -> Segmented<T> {
        self.group.handles = handles;
        self
    }

    /// Обработчик выбора: зовётся ровно один раз на смену значения — мышью,
    /// Enter/Space, стрелками и Invoke. Повторный выбор текущего и отключённый
    /// вариант обработчик не зовут.
    pub fn on_change<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, T, &mut Window, &mut Context<V>) + 'static,
    ) -> Segmented<T>
    where
        V: 'static,
    {
        self.group.core = Some(view_core(cx, self.values.clone(), handler));
        self
    }
}

impl<T> RenderOnce for Segmented<T>
where
    T: 'static,
{
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render_segmented(self.group, self.full, window, cx)
    }
}

/// Вкладки: разделы подробностей внутри экрана, полоска акцента под выбранной
/// (`tabs` в `anvil-ui`). Выбранное несёт не только цвет: полужирный текст и
/// полоска, а в дереве — роль `Tab` и `aria_selected`.
#[derive(gpui::IntoElement)]
pub struct Tabs {
    group: Group,
}

impl Tabs {
    /// Ряд вкладок с именем `name` для диктора, обязательной палитрой и
    /// выбранным индексом `selected` (вне диапазона — выбрана ни одна).
    pub fn new(palette: Palette, id: &'static str, name: &'static str, tabs: Vec<TabOption>, selected: usize) -> Tabs {
        let items = tabs
            .into_iter()
            .map(|tab| Item { label: tab.label, name: tab.name, icon: None, disabled: tab.disabled })
            .collect::<Vec<Item>>();
        let selected = if selected < items.len() { Some(selected) } else { None };
        Tabs { group: Group::new(palette, id, name, items, selected) }
    }

    /// Ручка фокуса на каждую вкладку, по числу вкладок (`tab_stop_handle` из
    /// состояния вида). У отключённой ручка не используется.
    pub fn focus_handles(mut self, handles: Vec<FocusHandle>) -> Tabs {
        self.group.handles = handles;
        self
    }

    /// Обработчик смены вкладки: зовётся ровно один раз на смену — мышью,
    /// Enter/Space, стрелками и Invoke. Повторный выбор текущей и отключённая
    /// вкладка обработчик не зовут.
    pub fn on_select<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
    ) -> Tabs
    where
        V: 'static,
    {
        let values: Vec<usize> = (0..self.group.items.len()).collect();
        self.group.core = Some(view_core(cx, values, handler));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render_tabs(self.group, window, cx)
    }
}

/// Подвесить выбор на включённый вариант: фокус, курсор-руку и все каналы в
/// одно ядро ([`fire`]). Стрелки двигают фокус в том же ядре — фокус и выбор
/// не расходятся; Enter/Space своего обработчика не имеют (клик синтезирует
/// GPUI), поэтому одна клавиша — одна активация.
fn enabled_item(
    mut element: Stateful<gpui::Div>,
    index: usize,
    flags: Rc<Vec<bool>>,
    selected: Option<usize>,
    handles: Rc<Vec<FocusHandle>>,
    core: Option<Core>,
) -> Stateful<gpui::Div> {
    if let Some(handle) = handles.get(index) {
        element = element.focusable().track_focus(handle);
    }
    element = element.cursor_pointer();
    if let Some(core) = core {
        let on_click = Rc::clone(&core);
        let click_flags = Rc::clone(&flags);
        element = element.on_click(move |_event, window, cx| {
            fire(&on_click, &click_flags, selected, index, window, cx);
        });
        let on_invoke = Rc::clone(&core);
        let invoke_flags = Rc::clone(&flags);
        element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
            fire(&on_invoke, &invoke_flags, selected, index, window, cx);
        });
        let on_key = Rc::clone(&core);
        let key_flags = Rc::clone(&flags);
        let key_handles = Rc::clone(&handles);
        element = element.on_key_down(move |event: &KeyDownEvent, window, cx| {
            let Some(direction) = key_direction(&event.keystroke.key) else { return };
            let Some(target) = arrow_target(&key_flags, index, direction) else { return };
            if let Some(handle) = key_handles.get(target) {
                handle.focus(window, cx);
            }
            fire(&on_key, &key_flags, selected, target, window, cx);
        });
    }
    element
}

fn render_segmented(group: Group, full: bool, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let palette = group.palette;
    let flags = group.flags();
    let handles = Rc::new(group.handles.clone());
    let contents: Vec<f32> = group.items.iter().map(|item| segment_content(window, item)).collect();
    let available = group.available_width;
    let stacked = full && available.is_some_and(|width| stacks_full(width, &contents));
    let segment_h = sizes::CONTROL_H - TRACK_PAD * 2.0;
    // Геометрия ползунка известна в обычном ряду и в full с заданной шириной;
    // full без ширины — прежняя подсветка выбранного сегмента без поездки.
    let thumb_known = !full || available.is_some();
    let rects: Vec<SlideRect> = if stacked {
        stacked_rects(available.unwrap_or(0.0), group.items.len())
    } else if full && available.is_some() {
        full_row_rects(available.unwrap(), group.items.len(), segment_h)
    } else {
        row_rects(&segment_widths(&contents), segment_h)
    };
    let current = group.selected.and_then(|index| rects.get(index).copied());
    let thumb_shown = thumb_known && current.is_some();
    let reduced = Motion::reduced(cx);
    let (prev, prev_slot) = if thumb_shown {
        prev_geometry(window, cx, ElementId::named_usize(group.id, PREV_KEY_SEGMENT), current, group.selected, reduced)
    } else {
        (None, Rc::new(RefCell::new(None)))
    };

    let mut track = div()
        .id(group.id)
        .role(Role::RadioGroup)
        .aria_label(group.name.to_owned())
        .flex()
        .p(sizes::px(TRACK_PAD))
        .rounded(sizes::px(TRACK_RADIUS))
        .bg(col(palette.raised))
        .border_1()
        .border_color(col(palette.border));
    track = if stacked { track.flex_col() } else { track.flex_row() };
    if let Some(width) = available.filter(|_| full) {
        track = track.w(sizes::px(width));
    }
    if thumb_shown {
        track = track.relative();
    }

    if thumb_shown {
        let cur = current.expect("thumb_shown — выбранный вариант есть");
        let thumb = div()
            .absolute()
            .left(sizes::px(cur.x))
            .top(sizes::px(cur.y))
            .w(sizes::px(cur.w))
            .h(sizes::px(cur.h))
            .rounded(sizes::px(SEGMENT_RADIUS))
            .bg(col(palette.card))
            .border_1()
            .border_color(col(palette.border_strong));
        track = if let Some(from) = prev {
            let id = ElementId::named_usize(group.id, group.items.len() + group.selected.unwrap_or(0));
            let shown_slot = prev_slot.clone();
            track.child(thumb.with_animation(
                id,
                crate::motion::animation(crate::motion::LAYOUT, Curve::Out),
                move |el, delta| {
                    let g = slide_rect(from, cur, delta);
                    if let Ok(mut slot) = shown_slot.try_borrow_mut()
                        && let Some(flight) = slot.as_mut()
                    {
                        flight.shown = g;
                    }
                    el.left(sizes::px(g.x)).top(sizes::px(g.y)).w(sizes::px(g.w)).h(sizes::px(g.h))
                },
            ))
        } else {
            track.child(thumb)
        };
    }

    for (index, item) in group.items.iter().enumerate() {
        let selected = group.selected == Some(index);
        let style = segment_style(&palette, selected, item.disabled);
        debug_assert!(
            item.disabled || handles.get(index).is_some(),
            "сегмент {} без ручки фокуса: передайте .focus_handles(tab_stop_handle на каждый вариант)",
            group.id
        );
        let mut element = div()
            .id(ElementId::named_usize(group.id, index))
            .role(Role::RadioButton)
            .aria_label(item.name.clone())
            .aria_toggled(segment_toggled(selected))
            .h(sizes::px(if stacked { sizes::SEGMENT_STACKED_H } else { segment_h }))
            .px(sizes::px(SEGMENT_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .gap(sizes::px(ICON_GAP))
            .rounded(sizes::px(SEGMENT_RADIUS))
            .border_1()
            .font(NOTE.font())
            .text_size(NOTE.size_px())
            .text_color(col(style.fg));
        // В столбике подпись у левого края, как в paint_segments(column).
        element = if stacked { element.justify_start() } else { element.justify_center() };
        if thumb_shown {
            element = element.border_color(col(TRANSPARENT));
        } else {
            element = element.border_color(col(style.border));
            if let Some(fill) = style.fill {
                element = element.bg(col(fill));
            }
        }
        if stacked {
            if let Some(rect) = rects.get(index) {
                element = element.w(sizes::px(rect.w));
            }
        } else if full {
            element = element.flex_1();
        }
        if let Some(icon) = item.icon {
            element = element.child(icon.element(sizes::px(SEGMENT_ICON), col(style.fg)));
        }
        element = element.child(item.label.clone());

        if !item.disabled {
            if !selected {
                element = element.hover(move |style| style.bg(col(palette.hover)));
            }
            if handles.get(index).is_some() {
                let focus_color = palette.accent_text;
                element = element.focus_visible(move |style| style.border_2().border_color(col(focus_color)));
            }
            element = enabled_item(
                element,
                index,
                Rc::clone(&flags),
                group.selected,
                Rc::clone(&handles),
                group.core.clone(),
            );
        }
        track = track.child(element);
    }
    track
}

fn render_tabs(group: Group, window: &mut Window, cx: &mut App) -> impl IntoElement {
    let palette = group.palette;
    let flags = group.flags();
    let handles = Rc::new(group.handles.clone());
    // Полоска ездит по замеренным подписям: выбранная полужирным шрифтом,
    // остальные обычным — как лейаутит их egui (`semibold(14)` у выбранной).
    let widths: Vec<f32> = group
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| {
            let role = if group.selected == Some(index) { TextRole::semibold(BODY.size) } else { BODY };
            text_width(window, &item.label, role)
        })
        .collect();
    let rects = tab_rects(&widths);
    let current = group.selected.and_then(|index| rects.get(index).copied());
    let reduced = Motion::reduced(cx);
    let (prev, prev_slot) = if current.is_some() {
        prev_geometry(window, cx, ElementId::named_usize(group.id, PREV_KEY_TABS), current, group.selected, reduced)
    } else {
        (None, Rc::new(RefCell::new(None)))
    };

    let mut row = div()
        .id(group.id)
        .role(Role::TabList)
        .aria_label(group.name.to_owned())
        .flex()
        .flex_row()
        .gap(sizes::px(TAB_GAP))
        .border_b_1()
        .border_color(col(palette.border));

    if let Some(cur) = current {
        row = row.relative();
        let bar_color = tab_style(&palette, true, false).bar;
        let bar = div()
            .absolute()
            .left(sizes::px(cur.x))
            .top(sizes::px(cur.y))
            .w(sizes::px(cur.w))
            .h(sizes::px(cur.h))
            .rounded(sizes::px(1.0))
            .bg(col(bar_color));
        row = if let Some(from) = prev {
            let id = ElementId::named_usize(group.id, group.items.len() + group.selected.unwrap_or(0));
            let shown_slot = prev_slot.clone();
            row.child(bar.with_animation(
                id,
                crate::motion::animation(crate::motion::LAYOUT, Curve::Out),
                move |el, delta| {
                    let g = slide_rect(from, cur, delta);
                    if let Ok(mut slot) = shown_slot.try_borrow_mut()
                        && let Some(flight) = slot.as_mut()
                    {
                        flight.shown = g;
                    }
                    el.left(sizes::px(g.x)).top(sizes::px(g.y)).w(sizes::px(g.w)).h(sizes::px(g.h))
                },
            ))
        } else {
            row.child(bar)
        };
    }

    for (index, item) in group.items.iter().enumerate() {
        let selected = group.selected == Some(index);
        let style = tab_style(&palette, selected, item.disabled);
        debug_assert!(
            item.disabled || handles.get(index).is_some(),
            "вкладка {} без ручки фокуса: передайте .focus_handles(tab_stop_handle на каждую вкладку)",
            group.id
        );
        let role: TextRole = if style.semibold { TextRole::semibold(BODY.size) } else { BODY };
        let mut element = div()
            .id(ElementId::named_usize(group.id, index))
            .role(Role::Tab)
            .aria_label(item.name.clone())
            .aria_selected(selected)
            .h(sizes::px(sizes::TABS_H))
            .flex()
            .flex_row()
            .items_center()
            .border_b_2()
            .border_color(col(TRANSPARENT))
            .font(role.font())
            .text_size(role.size_px())
            .text_color(col(style.fg))
            .child(item.label.clone());

        if !item.disabled {
            if !selected {
                element = element.hover(move |style| style.text_color(col(palette.text)));
            }
            if handles.get(index).is_some() {
                let focus_color = palette.accent_text;
                element = element.focus_visible(move |style| style.border_2().border_color(col(focus_color)));
            }
            element = enabled_item(
                element,
                index,
                Rc::clone(&flags),
                group.selected,
                Rc::clone(&handles),
                group.core.clone(),
            );
        }
        row = row.child(element);
    }
    row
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
    fn arrows_wrap_and_skip_disabled() {
        // Варианты: включён, отключён, включён, отключён.
        let flags = [false, true, false, true];
        assert_eq!(arrow_target(&flags, 0, Direction::Next), Some(2), "→ пропускает отключённый");
        assert_eq!(arrow_target(&flags, 2, Direction::Next), Some(0), "→ по кругу");
        assert_eq!(arrow_target(&flags, 0, Direction::Prev), Some(2), "← по кругу назад");
        assert_eq!(arrow_target(&flags, 2, Direction::Prev), Some(0));
        assert_eq!(arrow_target(&flags, 1, Direction::Next), Some(2), "от отключённого — к следующему включённому");
        assert_eq!(arrow_target(&flags, 1, Direction::Prev), Some(0));
        assert_eq!(arrow_target(&flags, 2, Direction::First), Some(0), "Home — первый включённый");
        assert_eq!(arrow_target(&flags, 0, Direction::Last), Some(2), "End — последний включённый");
    }

    #[test]
    fn arrows_have_nowhere_to_go_without_enabled() {
        assert_eq!(arrow_target(&[], 0, Direction::Next), None);
        assert_eq!(arrow_target(&[true, true], 0, Direction::Next), None, "все отключены");
        assert_eq!(arrow_target(&[true], 0, Direction::First), None);
        // Один включённый (флаги — отключённость: включён только индекс 0):
        // цель — он сам; выбор при этом не срабатывает (он уже выбран или это единственный).
        assert_eq!(arrow_target(&[false, true], 0, Direction::Next), Some(0));
        assert_eq!(
            arrow_target(&[false, true], 5, Direction::Next),
            Some(0),
            "исходный вне диапазона — первый включённый"
        );
        assert_eq!(arrow_target(&[false, true], 5, Direction::Prev), Some(0));
    }

    #[test]
    fn key_names_map_to_directions_only_for_arrows() {
        assert_eq!(key_direction("right"), Some(Direction::Next));
        assert_eq!(key_direction("down"), Some(Direction::Next));
        assert_eq!(key_direction("left"), Some(Direction::Prev));
        assert_eq!(key_direction("up"), Some(Direction::Prev));
        assert_eq!(key_direction("home"), Some(Direction::First));
        assert_eq!(key_direction("end"), Some(Direction::Last));
        // Enter/Space — не стрелки: их единственный путь — синтезированный клик GPUI.
        assert_eq!(key_direction("enter"), None);
        assert_eq!(key_direction("space"), None);
        assert_eq!(key_direction("tab"), None);
    }

    #[test]
    fn activation_needs_enabled_and_not_yet_selected() {
        let flags = [false, true, false];
        assert_eq!(activation_target(&flags, Some(0), 2), Some(2));
        assert_eq!(
            activation_target(&flags, Some(0), 0),
            None,
            "уже выбран — повторного события нет ни по одному каналу"
        );
        assert_eq!(activation_target(&flags, Some(0), 1), None, "отключённый не выбирается");
        assert_eq!(activation_target(&flags, None, 0), Some(0), "ничего не было выбрано — выбирает");
        assert_eq!(activation_target(&flags, Some(0), 7), None, "вне диапазона");
        // Живой путь Enter/Space и Invoke покрыт общим ядром: все каналы зовут fire с этим предикатом.
    }

    #[test]
    fn selected_value_finds_its_index() {
        #[derive(Debug, PartialEq, Clone, Copy)]
        enum Theme {
            Light,
            Dark,
        }
        assert_eq!(selected_index(&[Theme::Light, Theme::Dark], &Theme::Dark), Some(1));
        assert_eq!(selected_index(&[Theme::Light], &Theme::Dark), None);
        assert_eq!(selected_index(&[] as &[Theme], &Theme::Dark), None);
    }

    #[test]
    fn segment_styles_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            let selected = segment_style(&p, true, false);
            assert_eq!(selected.fill, Some(p.card), "выбранный сегмент — подложка card");
            assert_eq!(selected.border, p.border_strong);
            assert_eq!(selected.fg, p.text);

            let plain = segment_style(&p, false, false);
            assert_eq!(plain.fill, None, "невыбранный прозрачный — видна дорожка raised");
            assert_eq!(plain.border, TRANSPARENT);
            assert_eq!(plain.fg, p.weak);

            let off_selected = segment_style(&p, true, true);
            assert_eq!(off_selected.fill, Some(p.card));
            assert_eq!(off_selected.border, p.border_strong);
            assert_eq!(off_selected.fg, p.faint, "отключённый выбранный тихий, но подложка на месте");

            let off_plain = segment_style(&p, false, true);
            assert_eq!(off_plain.fill, None);
            assert_eq!(off_plain.fg, p.faint);
        }
    }

    #[test]
    fn tab_styles_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            let selected = tab_style(&p, true, false);
            assert_eq!(selected.bar, p.accent, "полоска выбранной вкладки — accent");
            assert_eq!(selected.fg, p.text);
            assert!(selected.semibold, "выбранная вкладка полужирная, как выбранный пункт");

            let plain = tab_style(&p, false, false);
            assert_eq!(plain.bar, TRANSPARENT, "невыбранная вкладка держит толщину полоски прозрачной");
            assert_eq!(plain.fg, p.weak);
            assert!(!plain.semibold);

            let off_selected = tab_style(&p, true, true);
            assert_eq!(off_selected.bar, p.accent, "отключённая выбранная вкладку всё ещё показывает");
            assert_eq!(off_selected.fg, p.faint);
            assert!(off_selected.semibold);

            assert_eq!(tab_style(&p, false, true).fg, p.faint);
        }
    }

    #[test]
    fn enabled_choice_text_reads_on_its_background() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                // Сегменты: выбранный текст на подложке card, невыбранный — weak на дорожке raised и на hover-подложке.
                assert!(
                    contrast(segment_style(&p, true, false).fg, p.card) >= 4.5,
                    "сегмент выбран / {} dark={dark}",
                    accent.name
                );
                for under in [p.raised, p.hover] {
                    assert!(
                        contrast(segment_style(&p, false, false).fg, under) >= 4.5,
                        "сегмент / {} dark={dark}",
                        accent.name
                    );
                }
                // Вкладки лежат на фоне экрана и карточек.
                for under in [p.bg, p.card, p.surface] {
                    assert!(
                        contrast(tab_style(&p, true, false).fg, under) >= 4.5,
                        "вкладка выбрана / {} dark={dark}",
                        accent.name
                    );
                    assert!(
                        contrast(tab_style(&p, false, false).fg, under) >= 4.5,
                        "вкладка / {} dark={dark}",
                        accent.name
                    );
                }
            }
        }
    }

    #[test]
    fn options_default_label_to_name_and_keep_flags() {
        let option = SegmentedOption::new(2usize, "Тёмная").icon(Icon::Moon).disabled(true);
        assert_eq!(option.value, 2);
        assert_eq!(&*option.name, "Тёмная");
        assert_eq!(&*option.label, "Тёмная", "подпись по умолчанию — то же имя");
        assert_eq!(option.icon, Some(Icon::Moon));
        assert!(option.disabled);

        let relabeled = SegmentedOption::new(1usize, "Открыть свойства раздела").label("Свойства");
        assert_eq!(&*relabeled.name, "Открыть свойства раздела", "имя не выводится из подписи");
        assert_eq!(&*relabeled.label, "Свойства");
        assert!(!relabeled.disabled);
        assert_eq!(relabeled.icon, None);

        let tab = TabOption::new("Обзор").disabled(true);
        assert_eq!(&*tab.name, "Обзор");
        assert_eq!(&*tab.label, "Обзор");
        assert!(tab.disabled);
    }

    #[test]
    fn constructors_keep_selected_and_names() {
        let p = Palette::new(false, Accent::default());
        let segmented = Segmented::new(
            p,
            "theme",
            "Тема",
            vec![SegmentedOption::new(0usize, "Светлая"), SegmentedOption::new(1usize, "Тёмная")],
            1,
        );
        assert_eq!(segmented.group.selected, Some(1));
        assert_eq!(segmented.group.items[1].name, SharedString::from("Тёмная"));
        assert!(!segmented.full);

        let tabs = Tabs::new(
            p,
            "item-tabs",
            "Разделы предмета",
            vec![TabOption::new("Обзор"), TabOption::new("Журнал").disabled(true)],
            9,
        );
        assert_eq!(tabs.group.selected, None, "выбранный индекс вне диапазона — выбрана ни одна, без паники");
        assert!(tabs.group.items[1].disabled);
    }

    #[test]
    fn stacks_full_matches_the_egui_rule() {
        // Доля (300 − 4) / 3 ≈ 98.7: подпись 80 с полями 16 помещается, 100 — нет.
        assert!(!stacks_full(300.0, &[80.0, 80.0, 80.0]));
        assert!(stacks_full(300.0, &[100.0, 80.0, 80.0]), "самая длинная подпись решает");
        // Ровно впритык (доля 96, нужно 96) — ещё не столбик: в egui условие строгое `>`.
        assert!(!stacks_full(292.0, &[80.0, 80.0, 80.0]));
        assert!(stacks_full(291.0, &[80.0, 80.0, 80.0]));
        assert!(!stacks_full(300.0, &[]), "пустой список не столбик");
    }

    #[test]
    fn row_full_and_stacked_geometry() {
        let rows = row_rects(&[40.0, 60.0, 50.0], 26.0);
        assert_eq!(rows[0], SlideRect { x: 2.0, y: 2.0, w: 40.0, h: 26.0 });
        assert_eq!(rows[1].x, 42.0);
        assert_eq!(rows[2].x, 102.0);

        let full = full_row_rects(304.0, 3, 26.0);
        assert_eq!(full[0].w, 100.0, "доля (304 − 4) / 3");
        assert_eq!(full[2].x, 202.0);
        assert!(full_row_rects(304.0, 0, 26.0).is_empty());

        let stacked = stacked_rects(204.0, 3);
        assert_eq!(stacked[0], SlideRect { x: 2.0, y: 2.0, w: 200.0, h: 26.0 });
        assert_eq!(stacked[1].y, 28.0, "строки по 26 без зазора, как в egui");
        assert_eq!(stacked[2].y, 54.0);

        let tabs = tab_rects(&[50.0, 30.0]);
        assert_eq!(tabs[0], SlideRect { x: 0.0, y: 30.0, w: 50.0, h: 2.0 }, "полоска 2 px снизу ряда 32");
        assert_eq!(tabs[1].x, 68.0, "50 + зазор 18");
    }

    #[test]
    fn slide_rect_interpolates_between_geometries() {
        let from = SlideRect { x: 2.0, y: 2.0, w: 40.0, h: 26.0 };
        let to = SlideRect { x: 42.0, y: 28.0, w: 200.0, h: 26.0 };
        assert_eq!(slide_rect(from, to, 0.0), from, "начало анимации — прежняя геометрия");
        assert_eq!(slide_rect(from, to, 1.0), to, "конец — текущая (её же даёт reduced motion у GPUI)");
        assert_eq!(slide_rect(from, to, 0.5), SlideRect { x: 22.0, y: 15.0, w: 120.0, h: 26.0 });
    }

    /// Кадр анимации в тесте: замыкание анимации пишет показанную геометрию
    /// в слот на каждый `delta` — здесь то же самое прямым вызовом.
    fn shown_at(slot: &mut Option<ThumbFlight>, at: SlideRect) {
        slot.as_mut().expect("полёт должен быть заведён").shown = at;
    }

    #[test]
    fn take_prev_settles_and_continues_flight() {
        let a = SlideRect { x: 2.0, y: 2.0, w: 40.0, h: 26.0 };
        let b = SlideRect { x: 42.0, y: 2.0, w: 60.0, h: 26.0 };
        let mut slot = None;
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None, "первый кадр: ездить не откуда");
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None, "покой: кадров и анимации нет");
        assert_eq!(take_prev(&mut slot, Some(b), Some(1), false), Some(a), "смена выбора: полёт от прежней геометрии");
        // Второй кадр того же полёта не обрывается (раньше — прыжок в конец).
        assert_eq!(take_prev(&mut slot, Some(b), Some(1), false), Some(a), "второй кадр полёта: движение продолжается");
        shown_at(&mut slot, slide_rect(a, b, 1.0));
        assert_eq!(
            take_prev(&mut slot, Some(b), Some(1), false),
            Some(a),
            "delta=1 показан в слоте: полёт завершён на месте"
        );
    }

    #[test]
    fn take_prev_continues_from_shown_position() {
        let a = SlideRect { x: 2.0, y: 2.0, w: 40.0, h: 26.0 };
        let b = SlideRect { x: 42.0, y: 2.0, w: 60.0, h: 26.0 };
        let c = SlideRect { x: 122.0, y: 2.0, w: 50.0, h: 26.0 };
        // A→B→C в середине пути: новый полёт стартует точно от показанной
        // координаты (не от прежней цели B) — непрерывность по числам.
        let mut slot = None;
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None);
        assert_eq!(take_prev(&mut slot, Some(b), Some(1), false), Some(a));
        let mid = slide_rect(a, b, 0.25);
        shown_at(&mut slot, mid);
        assert_eq!(take_prev(&mut slot, Some(c), Some(2), false), Some(mid), "A→B→C: старт от показанной mid, не от B");
        assert_eq!(
            take_prev(&mut slot, Some(c), Some(2), false),
            Some(mid),
            "второй полёт не обрывается на втором кадре"
        );
        // A→B→A в середине пути: обратно тоже от показанной позиции.
        let mut slot = None;
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None);
        assert_eq!(take_prev(&mut slot, Some(b), Some(1), false), Some(a));
        let mid = slide_rect(a, b, 0.5);
        shown_at(&mut slot, mid);
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), Some(mid), "A→B→A: старт от показанной mid, не от B");
    }

    #[test]
    fn take_prev_resets_on_geometry_change_without_selection() {
        let a = SlideRect { x: 2.0, y: 2.0, w: 40.0, h: 26.0 };
        let b = SlideRect { x: 42.0, y: 2.0, w: 60.0, h: 26.0 };
        // Та же выбранная вкладка, другая геометрия (resize/столбик/другой язык):
        // анимации нет, устаревший полёт сброшен в новую геометрию,
        // следующий кадр — покой (ничего не ездит).
        let resized = SlideRect { x: 50.0, y: 4.0, w: 70.0, h: 26.0 };
        let mut slot = None;
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None);
        assert_eq!(take_prev(&mut slot, Some(b), Some(1), false), Some(a));
        shown_at(&mut slot, slide_rect(a, b, 0.5));
        assert_eq!(take_prev(&mut slot, Some(resized), Some(1), false), None, "resize той же вкладки: без анимации");
        assert_eq!(slot.expect("слот заведён").shown, resized, "устаревший полёт сброшен в новую геометрию");
        assert_eq!(take_prev(&mut slot, Some(resized), Some(1), false), None, "после сброса покой");
    }

    #[test]
    fn take_prev_reduced_settles_without_flight() {
        let a = SlideRect { x: 2.0, y: 2.0, w: 40.0, h: 26.0 };
        let b = SlideRect { x: 42.0, y: 2.0, w: 60.0, h: 26.0 };
        let mut slot = None;
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None);
        assert_eq!(take_prev(&mut slot, Some(b), Some(1), true), None, "reduced: без полёта");
        assert_eq!(slot.expect("слот заведён").shown, b, "reduced: показанное сразу целевое");
        assert_eq!(
            take_prev(&mut slot, Some(b), Some(1), false),
            None,
            "после reduced покоя не запускает задним числом"
        );
        assert_eq!(take_prev(&mut slot, None, None, false), None, "выбранного нет — анимации нет");
        assert_eq!(take_prev(&mut slot, Some(a), Some(0), false), None, "после сброса — покой на месте");
    }

    #[test]
    fn segment_selected_state_is_toggled_not_selected() {
        // AccessKit/Windows: у RadioButton выбранность читается из toggled
        // (aria-checked), aria_selected игнорируется; у Tab наоборот — там
        // рендер ставит aria_selected и этот тест её не касается.
        assert_eq!(segment_toggled(true), Toggled::True);
        assert_eq!(segment_toggled(false), Toggled::False);
    }

    #[test]
    fn segment_widths_add_the_egui_fields() {
        assert_eq!(segment_widths(&[30.0, 51.0]), vec![50.0, 71.0], "содержимое + 10 + 10");
        assert!(segment_widths(&[]).is_empty());
    }
}
