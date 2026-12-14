//! Переключатель набора: подпись слева, тумблер справа, строка на всю ширину.
//!
//! Числа и цвета — те же, что у `switch` в `anvil-ui` (`crates/anvil-ui/src/widgets.rs`)
//! и в `docs/STYLE.md`: дорожка 34 × 20 (`sizes::SWITCH_TRACK_W/H`), ручка диаметром 14
//! с отступом 3 по краям, ход ручки 14, пилюля скруглением в полвысоты (`STYLE.md` §4.1).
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
    SpringAnimation, SpringConfig, Toggled, Window, div,
};

use crate::a11y::Semantics;
use crate::motion;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::BODY;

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

/// Диаметр ручки дорожки, px: в `anvil-ui` круг радиусом 7.
const KNOB_D: f32 = 14.0;
/// Отступ ручки от краёв дорожки, px: по вертикали (20 − 14) / 2, по горизонтали тот же.
const KNOB_INSET: f32 = 3.0;
/// Ход ручки, px: 34 − 14 − 2·3 = 14 (центры ручки в `anvil-ui` — от левого края + 10 до правого − 10).
const KNOB_TRAVEL: f32 = sizes::SWITCH_TRACK_W - KNOB_D - 2.0 * KNOB_INSET;
/// Приглушение отключённого переключателя (`gamma_multiply(0.45)` в `anvil-ui`).
const DIMMED: f32 = 0.45;
/// Допуск остано́ва пружины в долях хода: 0.01 от хода 14 px — 0.14 px, не виден.
/// С допуском GPUI по умолчанию (0.001) хвост хода тянулся бы до ~250 мс.
const SPRING_EPSILON: f32 = 0.01;
/// Безразмерное время укладки критически задемпфированной пружины до
/// [`SPRING_EPSILON`]: (1 + x)·e^−x ≈ 0.01 при x ≈ 6.64. Отсюда частота пружины
/// ω = SETTLE_X / `STATE` — укладка за ступень `STATE`, а не магические числа.
const SETTLE_X: f32 = 6.64;

/// Переключатель вкл/выкл. Собирается конструктором, свойства ставятся цепочкой;
/// рендер — через [`RenderOnce`], как принято в GPUI 0.3. Компонент контролируемый:
/// значение `bool` хранит вид программы, клик только просит переключить — переключатель
/// сам своё состояние не меняет.
#[derive(IntoElement)]
pub struct Switch {
    identity: Identity,
    value: bool,
    palette: Palette,
    label: SharedString,
    disabled: bool,
    focus: Option<FocusHandle>,
    handler: Option<CoreHandler>,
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
        Switch { identity, value, palette, label, disabled: false, focus: None, handler: None }
    }

    /// Узел переключателя: статический `id` как есть, списочный — составной.
    fn element_id(&self) -> ElementId {
        match &self.identity {
            Identity::Static(semantics) => ElementId::from(semantics.id().unwrap_or_default()),
            Identity::Owned { id, .. } => id.clone(),
        }
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично.
    fn accessible_name(&self) -> SharedString {
        match &self.identity {
            Identity::Static(semantics) => SharedString::from(semantics.name().unwrap_or_default()),
            Identity::Owned { name, .. } => name.clone(),
        }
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
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида ([`crate::a11y::tab_stop_handle`]).
    /// Необязательна только у отключённого переключателя, который в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> Switch {
        self.focus = Some(focus);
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
        let handler = Rc::new(RefCell::new(handler));
        let core = cx.listener(move |view, _event, window, cx| {
            handler.borrow_mut()(view, window, cx);
        });
        self.handler = Some(Rc::new(core));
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

/// Отступ ручки слева на фазе `t`: от [`KNOB_INSET`] до края дорожки минус ручка и отступ.
fn knob_offset(t: f32) -> f32 {
    KNOB_INSET + KNOB_TRAVEL * t.clamp(0.0, 1.0)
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
fn build_track(palette: Palette, on: bool, enabled: bool, focused: bool, t: f32) -> Div {
    let ring = if focused { palette.accent_text } else { gpui::Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 } };
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .w(sizes::px(sizes::SWITCH_TRACK_W + 2.0 * sizes::FOCUS_RING_W))
        .h(sizes::px(sizes::SWITCH_TRACK_H + 2.0 * sizes::FOCUS_RING_W))
        .rounded(sizes::px(sizes::SWITCH_TRACK_H / 2.0 + sizes::FOCUS_RING_W))
        .border_2()
        .border_color(gpui::Hsla::from(ring))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .w(sizes::px(sizes::SWITCH_TRACK_W))
                .h(sizes::px(sizes::SWITCH_TRACK_H))
                .rounded(sizes::px(sizes::SWITCH_TRACK_H / 2.0))
                .bg(gpui::Hsla::from(track_fill(&palette, t, enabled)))
                .child(
                    div()
                        .flex_none()
                        .w(sizes::px(KNOB_D))
                        .h(sizes::px(KNOB_D))
                        .ml(sizes::px(knob_offset(t)))
                        .rounded(sizes::px(KNOB_D / 2.0))
                        .bg(gpui::Hsla::from(knob_color(&palette, on, enabled))),
                ),
        )
}

impl RenderOnce for Switch {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.disabled || self.focus.is_some(),
            "переключатель {} без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))",
            self.element_id()
        );
        // Палитра пришла конструктором — обязательна на этапе компиляции.
        let palette = self.palette;
        let enabled = !self.disabled;
        let name = self.accessible_name();
        debug_assert!(!name.is_empty(), "переключатель без имени для диктора");

        let id = self.element_id();
        let mut element = div().id(id.clone());
        element = match (&self.focus, enabled) {
            (Some(focus), true) => element
                .role(Role::Switch)
                .aria_label(name.clone())
                .aria_toggled(toggled(self.value))
                .focusable()
                .track_focus(focus),
            // Отключённый (или без ручки в релизе): роль, имя и состояние остаются,
            // фокуса и остановки Tab нет — в цикл переключатель не попадает.
            _ => element.role(Role::Switch).aria_label(name.clone()).aria_toggled(toggled(self.value)),
        };

        let focused = enabled && self.focus.as_ref().is_some_and(|focus| focus.is_focused(window));
        let on = self.value;

        element = element
            .w_full()
            .h(sizes::px(sizes::CONTROL_H))
            .flex()
            .flex_row()
            .items_center()
            .gap(sizes::px(sizes::GAP_X))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .text_color(gpui::Hsla::from(dim(palette.text, enabled)))
                    .child(self.label.clone()),
            );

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
        let track_palette = palette;
        let animated_track = div().with_spring(
            id,
            SpringAnimation::new(spring_config()).to(target).from(target).with_epsilon(SPRING_EPSILON),
            move |_base, t| build_track(track_palette, on, enabled, focused, t),
        );
        element = element.child(animated_track);

        if enabled {
            element = element.cursor_pointer();
        }

        if fires(enabled, self.handler.is_some()) {
            let handler = self.handler.clone().expect("fires без обработчика не срабатывает");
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
        assert_eq!(KNOB_D, 14.0, "круг радиусом 7 в anvil-ui");
        assert_eq!(KNOB_TRAVEL, 14.0);
        assert_eq!(knob_offset(0.0), KNOB_INSET);
        assert_eq!(knob_offset(1.0), KNOB_INSET + KNOB_TRAVEL);
        // Ручка целиком внутри дорожки в обоих краях.
        assert_eq!(knob_offset(1.0) + KNOB_D + KNOB_INSET, sizes::SWITCH_TRACK_W);
        assert_eq!(knob_offset(-1.0), KNOB_INSET, "фаза ниже 0 зажата");
        assert_eq!(knob_offset(2.0), KNOB_INSET + KNOB_TRAVEL, "фаза выше 1 зажата");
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
        assert!(!sw.palette.dark, "светлая палитра осталась светлой");
        assert_eq!(sw.palette.bg, light.bg);
        assert_eq!(sw.palette.accent, light.accent);

        let dark = Palette::new(true, Accent::VIOLET);
        let sw_dark = Switch::new(dark, "check-updates", "Проверять при запуске", true);
        assert!(sw_dark.palette.dark);
        assert_eq!(sw_dark.palette.accent, dark.accent);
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
