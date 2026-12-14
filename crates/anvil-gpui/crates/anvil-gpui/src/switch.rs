//! Переключатели набора: [`Switch`] — подпись слева, тумблер справа, строка на всю
//! ширину; [`Toggle`] — та же логика в строку по содержимому: тумблер и подпись
//! справа от него, несколько в ряд, или без видимой подписи.
//!
//! Числа и цвета — те же, что у `switch`/`toggle` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md`: у `Switch` дорожка 34 × 20
//! (`sizes::SWITCH_TRACK_W/H`), ручка диаметром 14 с отступом 3 по краям, ход ручки
//! 14, пилюля скруглением в полвысоты (`STYLE.md` §4.1); у `Toggle` дорожка 30 × 18,
//! ручка диаметром 12 (радиус 6) с отступом 3, ход 12, пилюля в полвысоты (9),
//! высота элемента 26 и подпись 13.5 через 8 px справа от дорожки.
//! Выключенная дорожка — `border_strong`, включённая — `accent` (`STYLE.md` §2.2: accent
//! «включённого переключателя»), ручка выключенного — `card`, включённого — `on_accent`.
//! Отключённый переключатель приглушается ×0.45, как `gamma_multiply(0.45)` в наборе.
//! Переход ручки и заливки — пружина GPUI 0.3 (`with_spring`, цель 0/1).
//! Пружина хранит позицию и скорость в состоянии элемента GPUI и при смене цели
//! не сбрасывается: реверс в середине хода идёт от фактической промежуточной
//! позиции и скорости, без скачка на противоположный край. Пока пружина не
//! улеглась в допуск, GPUI сам просит кадры; улеглась — кадров в покое нет.
//! Настройка пружины выведена из ступени `STATE` (`docs/MOTION.md`, 180 мс):
//! критическое демпфирование без перелёта, время укладки ≈180 мс.
//! Первичная отрисовка не анимируется: `.from(target)` ставит новую пружину сразу
//! в цель. При уменьшенном движении GPUI пружину сразу кладёт в цель и кадров
//! не просит; состояние читается цветом дорожки и положением ручки. Палитра —
//! обязательный аргумент конструктора, как у [`crate::kbd::Kbd`]: без неё
//! переключатель на этапе компиляции не собирается, тёмная по умолчанию не
//! подставляется.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): `id` и имя для диктора —
//! обязательные аргументы конструктора, роль `Role::Switch`, состояние
//! `aria_toggled` и фокус с остановкой Tab ставит конструктор при рендере; узел без
//! имени не собрать. Подпись на экране по умолчанию совпадает с именем, но задаётся
//! отдельно ([`Switch::label`]) и никогда не выводится в имя автоматически.
//! Локализованное имя даёт вызывающий: `tr(lang, "…")` возвращает `&'static str`.
//!
//! Палитру и ручку фокуса передаёт вызывающий каждый кадр: тема приходит из сущности
//! настроек программы (`docs/GPUI-KIT.md` §3.3), ручку Tab хранят в состоянии вида
//! ([`crate::a11y::tab_stop_handle`]) — новая ручка каждый кадр теряла бы фокус.
//! Включённый переключатель без ручки — ошибка в отладочной сборке (`debug_assert`).
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod switch;
//! pub use switch::Switch;
//!
//! // в состоянии вида программы — ручка фокуса на каждый переключатель:
//! //   focus_updates: FocusHandle = tab_stop_handle(cx)  // один раз, в `with`
//! // отрисовка (состояние bool хранит вид и перекладывает его сюда каждый кадр):
//! Switch::new(palette, "check-updates", tr(lang, "Проверять при запуске"), self.check_updates)
//!     .focus(self.focus_updates.clone())
//!     .on_click(cx, |this, _window, cx| { this.check_updates = !this.check_updates; cx.notify(); })
//!
//! // Toggle — те же обязательные палитра и имя, подпись по умолчанию — имя же;
//! // пустая подпись (.label("")) — только дорожка, имя для диктора сохраняется:
//! Toggle::new(palette, "srgb", tr(lang, "sRGB"), self.srgb)
//!     .focus(self.focus_srgb.clone())
//!     .on_click(cx, |this, _window, cx| { this.srgb = !this.srgb; cx.notify(); })
//! ```
//!
//! Клавиатура: свой обработчик клавиш не нужен и вреден. GPUI 0.3 сам превращает
//! Enter/Space на сфокусированном элементе с `on_click` в клик, поэтому мышь,
//! Enter/Space и Invoke из дерева доступности идут одним каналом
//! [`Switch::on_click`] ровно по разу на нажатие. Второй обработчик Enter/Space
//! сверху даст двойное переключение. Место синтеза в GPUI 0.3.0 —
//! `src/elements/div.rs:3137-3201` (блок `if is_focused`): keydown запоминает
//! генерацию фокуса (3147-3159), keyup на enter/space без модификаторов при той
//! же генерации фокуса создаёт `ClickEvent::Keyboard` и зовёт клик-слушателей
//! элемента (3161-3201). `Button` сверяться с этим же местом.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnimationExt, App, ClickEvent, Context, Div, ElementId, FocusHandle, Role, SharedString,
    SpringAnimation, SpringConfig, Stateful, Toggled, Window, div,
};

use crate::a11y::Semantics;
use crate::motion;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, Role as TextRole};

/// Единое ядро активации: обработчик, доведённый до сигнатуры с событием клика.
/// Мышь, Enter/Space (синтезирует GPUI, см. шапку модуля) и Invoke вызывают одно и
/// то же ядро по `ClickEvent::default()` там, где события ввода нет.
type CoreHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Личность переключателя: статическая пара ([`Semantics`]) или списочная —
/// составной стабильный [`ElementId`] и владеющее имя (`String` из `format!`).
enum Identity {
    Static(Semantics),
    Owned { id: ElementId, name: SharedString },
}

/// Геометрия дорожки одного вида переключателя: размер, ручка и её отступ от краёв.
/// Ход, радиусы и смещение ручки выводятся из неё одним местом — у `Switch` и
/// `Toggle` логика общая, числа разные (см. шапку модуля).
#[derive(Debug, Clone, Copy, PartialEq)]
struct TrackGeometry {
    width: f32,
    height: f32,
    knob_d: f32,
    knob_inset: f32,
}

impl TrackGeometry {
    /// Ход ручки, px: ширина − диаметр − два отступа (центры ручки в `anvil-ui` —
    /// у `switch` от левого края +10 до правого −10, у `toggle` +9 до −9).
    fn travel(self) -> f32 {
        self.width - self.knob_d - 2.0 * self.knob_inset
    }

    /// Радиус ручки, px: половина диаметра (7 у `switch`, 6 у `toggle`).
    fn knob_radius(self) -> f32 {
        self.knob_d / 2.0
    }

    /// Скругление дорожки-пилюли, px: полвысоты (`STYLE.md` §4.1).
    fn track_radius(self) -> f32 {
        self.height / 2.0
    }

    /// Отступ ручки слева на фазе `t`: от отступа до края дорожки минус ручка и отступ.
    fn knob_offset(self, t: f32) -> f32 {
        self.knob_inset + self.travel() * t.clamp(0.0, 1.0)
    }
}

/// Дорожка `Switch`: 34 × 20, ручка диаметром 14 (радиус 7), отступ 3, ход 14.
const SWITCH_TRACK: TrackGeometry =
    TrackGeometry { width: sizes::SWITCH_TRACK_W, height: sizes::SWITCH_TRACK_H, knob_d: 14.0, knob_inset: 3.0 };
/// Дорожка `Toggle`: 30 × 18, ручка диаметром 12 (радиус 6), отступ 3, ход 12.
const TOGGLE_TRACK: TrackGeometry = TrackGeometry { width: 30.0, height: 18.0, knob_d: 12.0, knob_inset: 3.0 };
/// Высота элемента `Toggle`, px: в `anvil-ui` строка выделяется высотой 26, дорожка — по центру.
const TOGGLE_H: f32 = 26.0;
/// Подпись `Toggle`, px: в `anvil-ui` — `FontId::proportional(13.5)`; в шкале набора
/// такой ступени нет, поэтому роль заведена здесь, а не подбором ближайшей.
const TOGGLE_LABEL: TextRole = TextRole::new(13.5);
/// Зазор между дорожкой и подписью `Toggle`, px (`track_rect.right() + 8.0` в `anvil-ui`).
const TOGGLE_LABEL_GAP: f32 = sizes::GAP_X;
/// Приглушение отключённого переключателя (`gamma_multiply(0.45)` в `anvil-ui`).
const DIMMED: f32 = 0.45;
/// Допуск остано́ва пружины в долях хода: 0.01 от хода 14 px — 0.14 px, не виден.
/// С допуском GPUI по умолчанию (0.001) хвост хода тянулся бы до ~250 мс.
const SPRING_EPSILON: f32 = 0.01;
/// Безразмерное время укладки критически задемпфированной пружины до
/// [`SPRING_EPSILON`]: (1 + x)·e^−x ≈ 0.01 при x ≈ 6.64. Отсюда частота пружины
/// ω = SETTLE_X / `STATE` — укладка за ступень `STATE`, а не магические числа.
const SETTLE_X: f32 = 6.64;

/// Общее ядро обоих переключателей: личность, палитра, отключение, фокус и обработчик.
/// `Switch` и `Toggle` отличаются только геометрией и раскладкой (см. [`Variant`]);
/// семантика, пружина, цвета и каналы активации — здесь и в [`render_core`].
struct Shared {
    identity: Identity,
    palette: Palette,
    disabled: bool,
    focus: Option<FocusHandle>,
    handler: Option<CoreHandler>,
}

impl Shared {
    fn new(identity: Identity, palette: Palette) -> Shared {
        Shared { identity, palette, disabled: false, focus: None, handler: None }
    }

    /// Узел переключателя: статический `id` как есть, списочный — составной.
    #[allow(dead_code)] // только для тестов ниже; рендер идёт через ядро Shared
    fn element_id(&self) -> ElementId {
        match &self.identity {
            Identity::Static(semantics) => ElementId::from(semantics.id().unwrap_or_default()),
            Identity::Owned { id, .. } => id.clone(),
        }
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично.
    #[allow(dead_code)] // только для тестов ниже; рендер идёт через ядро Shared
    fn accessible_name(&self) -> SharedString {
        match &self.identity {
            Identity::Static(semantics) => SharedString::from(semantics.name().unwrap_or_default()),
            Identity::Owned { name, .. } => name.clone(),
        }
    }

    /// Обработчик переключения (ядро для `Switch::on_click`/`Toggle::on_click`):
    /// ставится на вид вызывающего через `cx.listener`, поэтому вид в ядро напрямую
    /// не попадает (`docs/GPUI-KIT.md` §3.2).
    fn set_handler<V>(&mut self, cx: &Context<V>, handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static)
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let core = cx.listener(move |view, _event, window, cx| {
            handler.borrow_mut()(view, window, cx);
        });
        self.handler = Some(Rc::new(core));
    }
}

/// Раскладка вида переключателя поверх общего ядра: геометрия дорожки, высота
/// элемента, роль подписи и порядок «подпись/дорожка» в строке.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Variant {
    /// Подпись слева, дорожка справа, строка на всю ширину (`Switch`).
    SwitchRow,
    /// Дорожка и подпись справа от неё, ширина по содержимому (`Toggle`).
    ToggleInline,
}

impl Variant {
    fn track(self) -> TrackGeometry {
        match self {
            Variant::SwitchRow => SWITCH_TRACK,
            Variant::ToggleInline => TOGGLE_TRACK,
        }
    }

    fn height(self) -> f32 {
        match self {
            Variant::SwitchRow => sizes::CONTROL_H,
            Variant::ToggleInline => TOGGLE_H,
        }
    }

    fn label_role(self) -> TextRole {
        match self {
            Variant::SwitchRow => BODY,
            Variant::ToggleInline => TOGGLE_LABEL,
        }
    }
}

/// Показывать ли подпись на экране: пустая — нет (у `Toggle` остаётся только дорожка;
/// имя для диктора при этом не меняется — оно задаётся конструктором отдельно).
fn shows_label(label: &str) -> bool {
    !label.is_empty()
}

/// Переключатель вкл/выкл. Собирается конструктором, свойства ставятся цепочкой;
/// рендер — через [`RenderOnce`], как принято в GPUI 0.3. Компонент контролируемый:
/// значение `bool` хранит вид программы, клик только просит переключить — переключатель
/// сам своё состояние не меняет.
#[derive(IntoElement)]
pub struct Switch {
    core: Shared,
    value: bool,
    label: SharedString,
}

impl Switch {
    /// Переключатель: палитра, `id` узла, имя для диктора и текущее значение — обязательны.
    /// Имя непустое (проверяет `Semantics::interactive`); подпись по умолчанию — оно же.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, value: bool) -> Switch {
        Switch::from_identity(
            Identity::Static(Semantics::interactive(id, name)),
            value,
            SharedString::from(name),
            palette,
        )
    }

    /// Списочный переключатель: стабильный составной `id` (`ElementId::named_usize`
    /// по индексу строки или из строки-ключа) и владеющее имя — `String` из `format!`
    /// или [`SharedString`] как есть. Строки не утекают: имя хранится владеюще.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, value: bool) -> Switch {
        let name: SharedString = name.into();
        Switch::from_identity(Identity::Owned { id, name: name.clone() }, value, name, palette)
    }

    fn from_identity(identity: Identity, value: bool, label: SharedString, palette: Palette) -> Switch {
        Switch { core: Shared::new(identity, palette), value, label }
    }

    /// Узел переключателя: статический `id` как есть, списочный — составной.
    #[allow(dead_code)] // только для тестов ниже; рендер идёт через ядро Shared
    fn element_id(&self) -> ElementId {
        self.core.element_id()
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично.
    #[allow(dead_code)] // только для тестов ниже; рендер идёт через ядро Shared
    fn accessible_name(&self) -> SharedString {
        self.core.accessible_name()
    }

    /// Подпись на экране слева от тумблера. Имя для диктора остаётся аргументом
    /// конструктора и из подписи не выводится. Пустая подпись — только дорожка справа.
    pub fn label(mut self, label: impl Into<SharedString>) -> Switch {
        self.label = label.into();
        self
    }

    /// Отключённый переключатель: приглушён (×0.45) целиком — подпись, дорожка и ручка;
    /// без фокуса и остановки Tab, без курсора-руки и без обработчиков — мышь, клавиши
    /// и Invoke его не переключают. Узел с ролью, именем и состоянием в дереве остаётся.
    pub fn disabled(mut self, disabled: bool) -> Switch {
        self.core.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида ([`crate::a11y::tab_stop_handle`]).
    /// Необязательна только у отключённого переключателя, который в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> Switch {
        self.core.focus = Some(focus);
        self
    }

    /// Обработчик переключения: его зовут клик мыши, Enter/Space на сфокусированном
    /// переключателе и Invoke из дерева доступности — ровно один раз на нажатие.
    /// Обработчик ставится на вид вызывающего через `cx.listener` (обёртку над слабой
    /// ссылкой на вид), поэтому вид в ядро напрямую не попадает (`docs/GPUI-KIT.md` §3.2);
    /// само значение переключатель не меняет — вид перекладывает новый `bool` при рендере.
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Switch
    where
        V: 'static,
    {
        self.core.set_handler(cx, handler);
        self
    }
}

/// Переключатель в строку (`toggle` в `anvil-ui`): тумблер и подпись справа от него,
/// шириной по содержимому — несколько в ряд («Инвертировать», «sRGB»). Логика та же,
/// что у [`Switch`] (общее ядро [`Shared`], пружина за `STATE`, палитра обязательна),
/// отличаются геометрия дорожки 30 × 18, высота 26 и подпись 13.5 справа.
/// Подпись может быть пустой (`.label("")`): тогда видна только дорожка, но имя для
/// диктора остаётся обязательным аргументом конструктора. Компонент контролируемый:
/// значение `bool` хранит вид программы, клик только просит переключить.
#[derive(IntoElement)]
pub struct Toggle {
    core: Shared,
    value: bool,
    label: SharedString,
}

impl Toggle {
    /// Переключатель в строку: палитра, `id` узла, имя для диктора и текущее значение —
    /// обязательны. Имя непустое (проверяет `Semantics::interactive`); подпись по
    /// умолчанию — оно же, пустая подпись задаётся `.label("")`.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, value: bool) -> Toggle {
        Toggle::from_identity(
            Identity::Static(Semantics::interactive(id, name)),
            value,
            SharedString::from(name),
            palette,
        )
    }

    /// Списочный переключатель в строку: стабильный составной `id` и владеющее имя —
    /// как у [`Switch::at`]. Подпись по умолчанию — имя же.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, value: bool) -> Toggle {
        let name: SharedString = name.into();
        Toggle::from_identity(Identity::Owned { id, name: name.clone() }, value, name, palette)
    }

    fn from_identity(identity: Identity, value: bool, label: SharedString, palette: Palette) -> Toggle {
        Toggle { core: Shared::new(identity, palette), value, label }
    }

    /// Узел переключателя: статический `id` как есть, списочный — составной.
    #[allow(dead_code)] // только для тестов ниже; рендер идёт через ядро Shared
    fn element_id(&self) -> ElementId {
        self.core.element_id()
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично.
    #[allow(dead_code)] // только для тестов ниже; рендер идёт через ядро Shared
    fn accessible_name(&self) -> SharedString {
        self.core.accessible_name()
    }

    /// Подпись на экране справа от тумблера. Имя для диктора остаётся аргументом
    /// конструктора и из подписи не выводится; пустая подпись — только дорожка
    /// (без видимой подписи), имя в дереве доступности сохраняется.
    pub fn label(mut self, label: impl Into<SharedString>) -> Toggle {
        self.label = label.into();
        self
    }

    /// Отключённый переключатель: приглушён (×0.45) целиком — дорожка, ручка и подпись;
    /// без фокуса и остановки Tab, без курсора-руки и без обработчиков — мышь, клавиши
    /// и Invoke его не переключают. Узел с ролью, именем и состоянием в дереве остаётся.
    pub fn disabled(mut self, disabled: bool) -> Toggle {
        self.core.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида ([`crate::a11y::tab_stop_handle`]).
    /// Необязательна только у отключённого переключателя, который в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> Toggle {
        self.core.focus = Some(focus);
        self
    }

    /// Обработчик переключения — как у [`Switch::on_click`]: клик мыши, Enter/Space
    /// на сфокусированном переключателе и Invoke из дерева доступности зовут его
    /// ровно один раз на нажатие; значение переключатель сам не меняет.
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Toggle
    where
        V: 'static,
    {
        self.core.set_handler(cx, handler);
        self
    }
}

/// Состояние для `aria_toggled`: включён — `True`, выключен — `False`
/// (`Mixed` у переключателя нет).
fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

/// Сработает ли переключатель сейчас: включён и обработчик поставлен. Один предикат
/// на все три канала (мышь, клавиши, Invoke) — отключённый не слушает ни один.
fn fires(enabled: bool, has_handler: bool) -> bool {
    enabled && has_handler
}

/// Приглушить цвет отключённого переключателя множителем [`DIMMED`]
/// (`gamma_multiply` в `anvil-ui`): цветные каналы ×0.45, прозрачность не трогаем.
fn dim(color: gpui::Rgba, enabled: bool) -> gpui::Rgba {
    if enabled {
        color
    } else {
        gpui::Rgba { r: color.r * DIMMED, g: color.g * DIMMED, b: color.b * DIMMED, a: color.a }
    }
}

/// Плавное смешение к другому цвету (`lerp_to_gamma` у дорожки в `anvil-ui`).
fn lerp(color: gpui::Rgba, to: gpui::Rgba, t: f32) -> gpui::Rgba {
    gpui::Rgba {
        r: color.r + (to.r - color.r) * t,
        g: color.g + (to.g - color.g) * t,
        b: color.b + (to.b - color.b) * t,
        a: color.a + (to.a - color.a) * t,
    }
}

/// Заливка дорожки на фазе `t` (0 — выключено, 1 — включено): от `border_strong`
/// к `accent`, отключённая — приглушённая.
fn track_fill(palette: &Palette, t: f32, enabled: bool) -> gpui::Rgba {
    dim(lerp(palette.border_strong, palette.accent, t.clamp(0.0, 1.0)), enabled)
}

/// Цвет ручки: включённого — `on_accent` поверх акцентной дорожки, выключенного —
/// `card` поверх `border_strong`; отключённая ручка приглушена.
fn knob_color(palette: &Palette, on: bool, enabled: bool) -> gpui::Rgba {
    dim(if on { palette.on_accent } else { palette.card }, enabled)
}

/// Цель пружины: включён — 1, выключен — 0.
fn spring_target(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// Настройка пружины перехода: масса 1, критическое демпфирование (без перелёта),
/// частота из ступени `STATE` — укладка за ~180 мс (см. [`SETTLE_X`]).
fn spring_config() -> SpringConfig {
    let omega = SETTLE_X / motion::STATE;
    SpringConfig::new(omega * omega, 2.0 * omega, 1.0)
}

/// Дорожка с ручкой на фазе `t`. Рамка фокуса — обёртка на 2 px вокруг дорожки:
/// кольцо рисуется поверх, геометрию ручки не сдвигает (как `focus_ring` в наборе).
fn build_track(palette: Palette, on: bool, enabled: bool, focused: bool, t: f32, track: TrackGeometry) -> Div {
    let ring = if focused { palette.accent_text } else { gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } };
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(sizes::px(track.width + 2.0 * sizes::FOCUS_RING_W))
        .h(sizes::px(track.height + 2.0 * sizes::FOCUS_RING_W))
        .rounded(sizes::px(track.track_radius() + sizes::FOCUS_RING_W))
        .border_2()
        .border_color(gpui::Hsla::from(ring))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .w(sizes::px(track.width))
                .h(sizes::px(track.height))
                .rounded(sizes::px(track.track_radius()))
                .bg(gpui::Hsla::from(track_fill(&palette, t, enabled)))
                .child(
                    div()
                        .flex_none()
                        .w(sizes::px(track.knob_d))
                        .h(sizes::px(track.knob_d))
                        .ml(sizes::px(track.knob_offset(t)))
                        .rounded(sizes::px(track.knob_radius()))
                        .bg(gpui::Hsla::from(knob_color(&palette, on, enabled))),
                ),
        )
}

/// Общий рендер обоих видов: семантика, пружина, цвета и каналы активации — одни;
/// [`Variant`] задаёт только геометрию, высоту, роль подписи и порядок детей.
/// Возврат — конкретный [`Stateful<Div>`] (узел с `id`), чтобы оба `RenderOnce`
/// делили одну реализацию.
fn render_core(core: Shared, value: bool, label: SharedString, variant: Variant, window: &mut Window) -> Stateful<Div> {
    debug_assert!(
        core.disabled || core.focus.is_some(),
        "переключатель {} без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))",
        core.element_id()
    );
    // Палитра пришла конструктором — обязательна на этапе компиляции.
    let palette = core.palette;
    let enabled = !core.disabled;
    let name = core.accessible_name();
    debug_assert!(!name.is_empty(), "переключатель без имени для диктора");

    let id = core.element_id();
    let mut element = div().id(id.clone());
    element = match (&core.focus, enabled) {
        (Some(focus), true) => element
            .role(Role::Switch)
            .aria_label(name.clone())
            .aria_toggled(toggled(value))
            .focusable()
            .track_focus(focus),
        // Отключённый (или без ручки в релизе): роль, имя и состояние остаются,
        // фокуса и остановки Tab нет — в цикл переключатель не попадает.
        _ => element.role(Role::Switch).aria_label(name.clone()).aria_toggled(toggled(value)),
    };

    let focused = enabled && core.focus.as_ref().is_some_and(|focus| focus.is_focused(window));
    let on = value;
    let label_role = variant.label_role();
    let gap = match variant {
        Variant::SwitchRow => sizes::GAP_X,
        Variant::ToggleInline => TOGGLE_LABEL_GAP,
    };

    element = element
        .h(sizes::px(variant.height()))
        .flex()
        .flex_row()
        .items_center()
        .gap(sizes::px(gap))
        .font(label_role.font())
        .text_size(label_role.size_px());
    if matches!(variant, Variant::SwitchRow) {
        element = element.w_full();
    }

    // Переход — пружина GPUI, а не Animation: состояние пружины (позиция и
    // скорость) GPUI хранит по id элемента (здесь — тот же `id` строки, стабильный
    // при любом значении) и переносит его через смену цели. Реверс в середине
    // хода поэтому идёт от фактической промежуточной позиции, без скачка к
    // противоположному краю. `.from(target)`: у новой пружины начальная позиция —
    // сразу цель, первичная отрисовка не анимируется и кадров не просит; повторный
    // рендер с тем же значением пружину не перезапускает. При уменьшенном движении
    // GPUI позицию сразу ставит в цель. Кадры — только пока пружина не улеглась
    // в SPRING_EPSILON; улеглась — done, и окно в покое.
    let target = spring_target(on);
    let track = variant.track();
    let track_palette = palette;
    let animated_track = div().with_spring(
        id,
        SpringAnimation::new(spring_config()).to(target).from(target).with_epsilon(SPRING_EPSILON),
        move |_base, t| build_track(track_palette, on, enabled, focused, t, track),
    );

    let label_element = div().text_color(gpui::Hsla::from(dim(palette.text, enabled))).child(label.clone());
    element = match variant {
        // Switch: подпись слева на всю оставшуюся ширину (длинная — многоточием), дорожка справа.
        Variant::SwitchRow => {
            element.child(label_element.flex_1().min_w(sizes::px(0.0)).truncate()).child(animated_track)
        }
        // Toggle: дорожка слева, подпись справа по содержимому (без переноса — как
        // `layout_no_wrap` в `anvil-ui`); пустая подпись не добавляется вовсе, и зазора
        // после дорожки нет.
        Variant::ToggleInline => {
            let mut element = element.child(animated_track);
            if shows_label(label.as_ref()) {
                element = element.child(label_element.flex_none());
            }
            element
        }
    };

    if enabled {
        element = element.cursor_pointer();
    }

    if fires(enabled, core.handler.is_some()) {
        let handler = core.handler.clone().expect("fires без обработчика не срабатывает");
        let on_click = Rc::clone(&handler);
        element = element.on_click(move |event, window, cx| on_click(event, window, cx));
        let on_a11y = Rc::clone(&handler);
        element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
            on_a11y(&ClickEvent::default(), window, cx);
        });
        // Enter/Space: обработчик клавиш не ставим — GPUI превращает их в тот же
        // on_click на сфокусированном элементе (см. шапку модуля).
    }

    element
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        render_core(self.core, self.value, self.label, Variant::SwitchRow, window)
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        render_core(self.core, self.value, self.label, Variant::ToggleInline, window)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{Lang, tr};
    use crate::palette::Accent;

    #[test]
    fn geometry_matches_anvil_ui_switch() {
        assert_eq!(sizes::SWITCH_TRACK_W, 34.0);
        assert_eq!(sizes::SWITCH_TRACK_H, 20.0);
        assert_eq!(SWITCH_TRACK.width, 34.0);
        assert_eq!(SWITCH_TRACK.height, 20.0);
        assert_eq!(SWITCH_TRACK.knob_d, 14.0, "круг радиусом 7 в anvil-ui");
        assert_eq!(SWITCH_TRACK.knob_radius(), 7.0);
        assert_eq!(SWITCH_TRACK.track_radius(), 10.0, "пилюля в полвысоты");
        assert_eq!(SWITCH_TRACK.knob_inset, 3.0);
        assert_eq!(SWITCH_TRACK.travel(), 14.0);
        assert_eq!(SWITCH_TRACK.knob_offset(0.0), SWITCH_TRACK.knob_inset);
        assert_eq!(SWITCH_TRACK.knob_offset(1.0), SWITCH_TRACK.knob_inset + SWITCH_TRACK.travel());
        // Ручка целиком внутри дорожки в обоих краях.
        assert_eq!(SWITCH_TRACK.knob_offset(1.0) + SWITCH_TRACK.knob_d + SWITCH_TRACK.knob_inset, SWITCH_TRACK.width);
        assert_eq!(SWITCH_TRACK.knob_offset(-1.0), SWITCH_TRACK.knob_inset, "фаза ниже 0 зажата");
        assert_eq!(
            SWITCH_TRACK.knob_offset(2.0),
            SWITCH_TRACK.knob_inset + SWITCH_TRACK.travel(),
            "фаза выше 1 зажата"
        );
        // Вариант Switch: высота строки управления, подпись основным текстом.
        assert_eq!(Variant::SwitchRow.height(), sizes::CONTROL_H);
        assert_eq!(Variant::SwitchRow.label_role(), BODY);
        assert_eq!(Variant::SwitchRow.track(), SWITCH_TRACK);
    }

    #[test]
    fn geometry_matches_anvil_ui_toggle() {
        // toggle в anvil-ui: дорожка 30×18, ручка круг радиусом 6 (диаметр 12),
        // центры — от левого края +9 до правого −9, пилюля радиусом 9.
        assert_eq!(TOGGLE_TRACK.width, 30.0);
        assert_eq!(TOGGLE_TRACK.height, 18.0);
        assert_eq!(TOGGLE_TRACK.knob_d, 12.0, "круг радиусом 6 в anvil-ui");
        assert_eq!(TOGGLE_TRACK.knob_radius(), 6.0);
        assert_eq!(TOGGLE_TRACK.track_radius(), 9.0, "rect_filled(..., 9) в anvil-ui");
        assert_eq!(TOGGLE_TRACK.knob_inset, 3.0);
        assert_eq!(TOGGLE_TRACK.travel(), 12.0);
        assert_eq!(TOGGLE_TRACK.knob_offset(0.0), 3.0);
        assert_eq!(TOGGLE_TRACK.knob_offset(1.0), 15.0);
        // Центры ручки: левый край + отступ + радиус = 9, правый − 9.
        assert_eq!(TOGGLE_TRACK.knob_offset(0.0) + TOGGLE_TRACK.knob_radius(), 9.0);
        assert_eq!(TOGGLE_TRACK.knob_offset(1.0) + TOGGLE_TRACK.knob_radius(), TOGGLE_TRACK.width - 9.0);
        // Ручка целиком внутри дорожки в обоих краях, фаза зажата в 0..1.
        assert_eq!(TOGGLE_TRACK.knob_offset(1.0) + TOGGLE_TRACK.knob_d + TOGGLE_TRACK.knob_inset, TOGGLE_TRACK.width);
        assert_eq!(TOGGLE_TRACK.knob_offset(-1.0), TOGGLE_TRACK.knob_inset, "фаза ниже 0 зажата");
        assert_eq!(
            TOGGLE_TRACK.knob_offset(2.0),
            TOGGLE_TRACK.knob_inset + TOGGLE_TRACK.travel(),
            "фаза выше 1 зажата"
        );
        // Высота элемента и подпись: строка 26, подпись 13.5 через 8 px справа.
        assert_eq!(TOGGLE_H, 26.0);
        assert_eq!(TOGGLE_LABEL.size, 13.5);
        assert_eq!(TOGGLE_LABEL_GAP, 8.0);
        assert_eq!(Variant::ToggleInline.height(), 26.0);
        assert_eq!(Variant::ToggleInline.label_role(), TOGGLE_LABEL);
        assert_eq!(Variant::ToggleInline.track(), TOGGLE_TRACK);
    }

    /// Смена направления в середине хода: пружина идёт от фактической позиции
    /// и скорости, а не прыгает к противоположному краю (старый ход на Animation
    /// с id от значения стартовал с 1.0). Чистая математика GPUI `SpringConfig::step` —
    /// та же, что зовёт `SpringAnimationElement` каждый кадр.
    #[test]
    fn spring_reverses_mid_flight_without_jump() {
        use gpui::SpringState;

        let config = spring_config();
        // Половина ступени STATE в сторону включения: ручка в полёте, ещё не у цели.
        let mid = config.step(SpringState { position: 0.0, velocity: 0.0 }, spring_target(true), 0.09);
        assert!(mid.position > 0.0 && mid.position < 1.0, "в полёте: {}", mid.position);
        assert!(mid.velocity > 0.0, "скорость к цели включения: {}", mid.velocity);

        // Реверс в той же точке: первый шаг к новой цели сохраняет импульс —
        // позиция чуть доезжает по инерции и остаётся рядом с промежуточной,
        // а не скачет к 1.0 (противоположный край) и не к 0.
        let after = config.step(mid, spring_target(false), 0.005);
        assert!(after.position > mid.position, "импульс сохранён: {} -> {}", mid.position, after.position);
        assert!(after.position < mid.position + 0.1, "без скачка: {} -> {}", mid.position, after.position);
        assert!(after.position < 0.95, "не у противоположного края: {}", after.position);

        // Дальше пружина разворачивается и укладывается в новую цель.
        let mut state = after;
        for _ in 0..200 {
            state = config.step(state, spring_target(false), 0.005);
        }
        assert!(config.is_settled(state, spring_target(false), SPRING_EPSILON), "улеглась в 0: {state:?}");
        assert!(state.position.abs() < SPRING_EPSILON, "конец у цели 0: {}", state.position);
    }

    /// Повтор на том же значении: ход не перезапускается. В полёте к той же цели —
    /// монотонный доводок от текущей позиции; у цели — неподвижность (первичная
    /// отрисовка `.from(target)` и повторные рендеры кадров не просят).
    #[test]
    fn spring_repeat_same_value_does_not_restart() {
        use gpui::SpringState;

        let config = spring_config();
        let mid = config.step(SpringState { position: 0.0, velocity: 0.0 }, spring_target(true), 0.09);

        // Тот же рендер с тем же значением: шаг к той же цели от промежуточной
        // позиции — ближе к цели, но не сброс к старту и не скачок в цель.
        let next = config.step(mid, spring_target(true), 0.005);
        assert!(next.position > mid.position && next.position < 1.0, "{} -> {}", mid.position, next.position);

        // У цели повторное значение — тождество: позиция и скорость не меняются.
        let settled = SpringState { position: spring_target(true), velocity: 0.0 };
        assert_eq!(config.step(settled, spring_target(true), 0.09), settled);
        let settled_off = SpringState { position: spring_target(false), velocity: 0.0 };
        assert_eq!(config.step(settled_off, spring_target(false), 0.09), settled_off);
    }

    /// Первичная отрисовка: начальное состояние пружины (`.from(target)`, скорость 0)
    /// уже улеглось в допуск для обоих значений — GPUI кадр не попросит.
    #[test]
    fn spring_initial_state_is_settled() {
        use gpui::SpringState;

        let config = spring_config();
        assert_eq!(spring_target(true), 1.0);
        assert_eq!(spring_target(false), 0.0);
        for on in [true, false] {
            let initial = SpringState { position: spring_target(on), velocity: 0.0 };
            assert!(config.is_settled(initial, spring_target(on), SPRING_EPSILON), "on={on}");
        }
    }

    /// Палитра обязательна конструктором (как у `Kbd`): переданная светлая хранится
    /// как есть — собрать переключатель без палитры не даёт компилятор, запасной
    /// тёмной темы нет.
    #[test]
    fn palette_is_mandatory_and_not_replaced() {
        let light = Palette::new(false, Accent::BLUE);
        let sw = Switch::new(light, "check-updates", "Проверять при запуске", true);
        assert!(!sw.core.palette.dark, "светлая палитра осталась светлой");
        assert_eq!(sw.core.palette.bg, light.bg);
        assert_eq!(sw.core.palette.accent, light.accent);

        let dark = Palette::new(true, Accent::VIOLET);
        let sw_dark = Switch::new(dark, "check-updates", "Проверять при запуске", true);
        assert!(sw_dark.core.palette.dark);
        assert_eq!(sw_dark.core.palette.accent, dark.accent);

        // У Toggle палитра так же обязательна конструктором и не заменяется.
        let tg = Toggle::new(light, "check-updates", "Проверять при запуске", false);
        assert!(!tg.core.palette.dark, "светлая палитра осталась светлой");
        assert_eq!(tg.core.palette.accent, light.accent);
        let tg_dark = Toggle::new(dark, "check-updates", "Проверять при запуске", true);
        assert!(tg_dark.core.palette.dark);
        assert_eq!(tg_dark.core.palette.accent, dark.accent);
    }

    /// Смешение в `f32` не обязано давать бит-в-бит целевой цвет на краях хода:
    /// разница до шага 1/255 по каналу — тот же цвет для глаза и для GPUI.
    fn assert_color_close(got: gpui::Rgba, want: gpui::Rgba, what: &str) {
        let step = 1.0 / 255.0 + 1e-6;
        assert!(
            (got.r - want.r).abs() <= step
                && (got.g - want.g).abs() <= step
                && (got.b - want.b).abs() <= step
                && (got.a - want.a).abs() <= step,
            "{what}: {got:?} против {want:?}"
        );
    }

    #[test]
    fn track_and_knob_colors_in_both_themes() {
        for dark in [true, false] {
            for accent in Accent::ALL {
                let p = Palette::new(dark, accent);
                assert_color_close(track_fill(&p, 0.0, true), p.border_strong, &format!("dark {dark} {}", accent.name));
                assert_color_close(track_fill(&p, 1.0, true), p.accent, &format!("dark {dark} {}", accent.name));
                assert_eq!(knob_color(&p, true, true), p.on_accent, "dark {dark} {}", accent.name);
                assert_eq!(knob_color(&p, false, true), p.card, "dark {dark} {}", accent.name);
                // Середина хода — ровно полпути между дорожками.
                let mid = track_fill(&p, 0.5, true);
                assert!((mid.r - (p.border_strong.r + p.accent.r) / 2.0).abs() < 1e-6, "dark {dark} {}", accent.name);
            }
        }
    }

    #[test]
    fn disabled_dims_everything_and_never_fires() {
        let p = Palette::new(true, Accent::VIOLET);
        let dimmed = dim(p.accent, false);
        assert_eq!(dimmed.r, p.accent.r * DIMMED);
        assert_eq!(dimmed.g, p.accent.g * DIMMED);
        assert_eq!(dimmed.b, p.accent.b * DIMMED);
        assert_eq!(dimmed.a, p.accent.a, "прозрачность не трогаем");
        assert_eq!(dim(p.accent, true), p.accent);
        assert_color_close(track_fill(&p, 1.0, false), dimmed, "приглушённая заливка на конце хода");
        assert_eq!(knob_color(&p, false, false).r, p.card.r * DIMMED);

        assert!(fires(true, true));
        assert!(!fires(false, true), "отключённый не слушает ни мышь, ни клавиши, ни Invoke");
        assert!(!fires(true, false), "без обработчика переключать нечего");
        assert!(!fires(false, false));
    }

    #[test]
    fn toggled_state_and_localized_names() {
        assert_eq!(toggled(true), Toggled::True);
        assert_eq!(toggled(false), Toggled::False);

        let p = Palette::new(true, Accent::VIOLET);
        // Имя — обязательный аргумент конструктора, подпись по умолчанию — оно же.
        let sw = Switch::new(p, "check-updates", tr(Lang::Ru, "Проверять при запуске"), true);
        assert_eq!(sw.accessible_name().as_ref(), "Проверять при запуске");
        assert_eq!(sw.label.as_ref(), "Проверять при запуске");
        assert_eq!(sw.element_id(), ElementId::from("check-updates"));

        // Локализованное имя приходит из словаря набора тем же путём.
        let sw_en = Switch::new(p, "check-updates", tr(Lang::En, "Проверять при запуске"), false);
        assert_eq!(sw_en.accessible_name().as_ref(), "Check on startup");

        // Подпись отдельно от имени: имя не выводится из подписи.
        let sw_label = Switch::new(p, "sound", "Звук", false).label("Включить звук");
        assert_eq!(sw_label.accessible_name().as_ref(), "Звук");
        assert_eq!(sw_label.label.as_ref(), "Включить звук");

        // Спискочный путь: составной id и владеющее имя из format! без утечек.
        let sw_list = Switch::at(p, ElementId::named_usize("project-on", 3), format!("Проект {}", 3), true);
        assert_eq!(sw_list.accessible_name().as_ref(), "Проект 3");
        assert_eq!(sw_list.element_id(), ElementId::named_usize("project-on", 3));
    }

    #[test]
    fn toggle_names_label_and_no_visible_label() {
        let p = Palette::new(true, Accent::VIOLET);
        // Имя — обязательный аргумент конструктора; подпись по умолчанию — оно же.
        let tg = Toggle::new(p, "check-updates", tr(Lang::Ru, "Проверять при запуске"), true);
        assert_eq!(tg.accessible_name().as_ref(), "Проверять при запуске");
        assert_eq!(tg.label.as_ref(), "Проверять при запуске");
        assert_eq!(tg.element_id(), ElementId::from("check-updates"));
        assert!(shows_label(tg.label.as_ref()), "подпись по умолчанию видна справа");

        // EN-имя тем же словарём: имя не выводится из подписи и не наоборот.
        let tg_en = Toggle::new(p, "check-updates", tr(Lang::En, "Проверять при запуске"), false);
        assert_eq!(tg_en.accessible_name().as_ref(), "Check on startup");
        assert_eq!(tg_en.label.as_ref(), "Check on startup");

        // Подпись отдельно от имени: смена подписи имя не трогает.
        let tg_label = Toggle::new(p, "srgb", "sRGB включён", false).label("sRGB");
        assert_eq!(tg_label.accessible_name().as_ref(), "sRGB включён");
        assert_eq!(tg_label.label.as_ref(), "sRGB");

        // Без видимой подписи: пустая подпись скрывает текст, доступное имя сохраняется.
        let tg_bare = Toggle::new(p, "invert", "Инвертировать", false).label("");
        assert_eq!(tg_bare.accessible_name().as_ref(), "Инвертировать", "имя обязательно и при пустой подписи");
        assert_eq!(tg_bare.label.as_ref(), "");
        assert!(!shows_label(tg_bare.label.as_ref()), "пустая подпись не рисуется");

        assert!(shows_label("sRGB"));
        assert!(!shows_label(""));

        // Спискочный путь: составной id и владеющее имя из format! без утечек.
        let tg_list = Toggle::at(p, ElementId::named_usize("project-on", 3), format!("Проект {}", 3), true);
        assert_eq!(tg_list.accessible_name().as_ref(), "Проект 3");
        assert_eq!(tg_list.label.as_ref(), "Проект 3");
        assert_eq!(tg_list.element_id(), ElementId::named_usize("project-on", 3));
        let tg_list_bare = Toggle::at(p, ElementId::named_usize("project-on", 4), "Проект 4", false).label("");
        assert_eq!(tg_list_bare.accessible_name().as_ref(), "Проект 4");
        assert!(!shows_label(tg_list_bare.label.as_ref()));
    }

    #[test]
    fn toggle_disabled_shares_switch_core() {
        let p = Palette::new(false, Accent::TEAL);
        // Отключённый Toggle: то же приглушение ×0.45 и тот же запрет срабатывания.
        let tg = Toggle::new(p, "sound", "Звук", true).disabled(true);
        assert!(tg.core.disabled);
        assert_eq!(tg.core.palette.accent, p.accent);
        assert_eq!(dim(p.accent, !tg.core.disabled).r, p.accent.r * DIMMED);
        assert!(!fires(!tg.core.disabled, true), "отключённый Toggle не слушает ни один канал");
        // Включённый без обработчика тоже не срабатывает — как Switch.
        let tg_on = Toggle::new(p, "sound", "Звук", true);
        assert!(!tg_on.core.disabled);
        assert!(!fires(!tg_on.core.disabled, tg_on.core.handler.is_some()));
        // Состояние в дереве — то же aria_toggled, что у Switch.
        assert_eq!(toggled(tg.value), Toggled::True);
        assert_eq!(toggled(tg_on.value), Toggled::True);
    }

    #[test]
    fn motion_uses_state_step() {
        use gpui::SpringState;

        assert_eq!(motion::STATE, 0.18, "docs/MOTION.md: STATE 180 мс");
        // Пружина выведена из STATE: критическое демпфирование (ζ=1, без перелёта),
        // укладка от края до края за ступень с допуском на 0.01 хода.
        let config = spring_config();
        let (omega, zeta) = config.canonical();
        assert!((omega - SETTLE_X / motion::STATE).abs() < 1e-3, "ω={omega}");
        assert!((zeta - 1.0).abs() < 1e-4, "ζ={zeta}");
        let settle = config.settle_time(SpringState { position: 0.0, velocity: 0.0 }, 1.0, SPRING_EPSILON);
        assert!((settle.as_secs_f32() - motion::STATE).abs() < 0.06, "укладка {} мс около STATE", settle.as_millis());
    }
}
