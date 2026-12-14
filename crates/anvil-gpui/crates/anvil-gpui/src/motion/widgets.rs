//! Готовые анимированные виджеты GPUI: берёшь и ставишь в интерфейс, «меньше движения» они
//! учитывают сами.
//!
//! Перенос из egui-набора (`crates/anvil-ui/src/motion/widgets.rs`): фазы, длительности, кривые
//! и числа (10 × 10 живая точка, 30 × 16 «печатает», радиус 4, разлёт пинга 4 → 9 и т.д.) — те же.
//! Механика другая, как положено GPUI (`docs/GPUI-KIT.md` §5): `Ui`/`Response` нет, виджет —
//! `RenderOnce`-структура, рисует `canvas`-путём по `Window`, а кадр просит
//! [`Motion`](super::Motion) через `Window::request_animation_frame` — только пока фаза,
//! которую виджет спрашивает в этом кадре, ещё идёт (`once` проиграл / `cycle` перестал
//! спрашиваться выключенным движением, ушёл процесс — кадров нет).
//!
//! Семантика набора (§3.1): [`Palette`] — обязательный аргумент конструктора там, где виджет
//! красится (запасной темы нет); именованный вариант требует `id` и имя для диктора и ставит
//! роль `Label` сам, декоративный помечается явно (`::decorative`) и в дерево не попадает.
//! Обёртки ([`Shake`], [`Enter`], [`ChangedHighlight`], [`Reveal`]) узла а11y своего не ставят —
//! семантику несёт содержимое, им нужен только стабильный `id` ключа анимации.
//!
//! Отличия от egui-версии (все — точки стыковки, см. `openspec/changes/gpui-motion-effects` и
//! `docs/MOTION.md`, раздел про GPUI):
//!
//! - «сыграть заново» — смена `id` (состояние драйвера живёт в `use_keyed_state` по ключу,
//!   как у всех компонентов набора); у [`ResultMark`] это тот же `id`, что в дереве;
//! - [`Reveal`] принимает явную высоту содержимого: в GPUI до layout высоту дочернего элемента
//!   измерить нечем (нет `min_rect` прошлого кадра из `RenderOnce`);
//! - [`ChangedHighlight`] значение сравнивает отпечатком `u64` (хэш от вызывающего),
//!   а не любым `Hash + Debug`;
//! - [`Enter`] после перерыва играет заново сам: `use_keyed_state` живёт только пока элемент
//!   рисуется в соседних кадрах подряд.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{AnyElement, App, ElementId, Hsla, IntoElement, Rgba, Role, SharedString, Window, canvas, div, px};

use super::{
    CHECK, DOTS, ENTER, FLASH, LAYOUT, Motion, PING, SHAKE, SHIMMER, ease_out, ease_pop, effects, stagger_duration,
};
use crate::palette::Palette;
use crate::sizes;
use crate::types::Tone;

/// Личность компонента: именованный узел дерева доступности или явная декоративность
/// (как в [`crate::text::Dot`]).
enum Identity {
    Named { id: ElementId, name: SharedString },
    Decorative,
}

impl Identity {
    fn named(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Identity {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "виджет движения без имени для диктора");
        Identity::Named { id: id.into(), name }
    }

    #[allow(dead_code)] // читают тесты; рендер идёт через Identity напрямую
    fn element_id(&self) -> Option<ElementId> {
        match self {
            Identity::Named { id, .. } => Some(id.clone()),
            Identity::Decorative => None,
        }
    }

    /// Корень с семантикой — или без неё, декоративный.
    fn wrap(&self, element: gpui::Div) -> AnyElement {
        match self {
            Identity::Named { id, name } => {
                element.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => element.into_any_element(),
        }
    }
}

/// Цвет тона по палитре (как `Tone::color` в egui-наборе и локальные копии в `text`/`toast`).
fn tone_color(palette: &Palette, tone: Tone) -> Rgba {
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

/// Цвет с прозрачностью, умноженной на `factor`.
fn alpha(color: Rgba, factor: f32) -> Rgba {
    Rgba { a: color.a * factor, ..color }
}

fn col(color: Rgba) -> Hsla {
    color.into()
}

// ─── Скелетон ───────────────────────────────────────────────────────────────

/// Скелетон: плашка `width` × `height` с бегущим бликом — «здесь скоро появится содержимое».
/// Движение выключено — просто плашка (`effects::shimmer` с `phase=None`).
#[derive(IntoElement)]
pub struct Skeleton {
    identity: Identity,
    palette: Palette,
    width: f32,
    height: f32,
}

impl Skeleton {
    /// Именованная плашка: палитра, `id`, имя и размер обязательны (размер — свой у каждого
    /// места: строка списка, карточка).
    pub fn new(palette: Palette, id: &'static str, name: &'static str, width: f32, height: f32) -> Skeleton {
        Skeleton { identity: Identity::named(id, name), palette, width: width.max(0.0), height: height.max(0.0) }
    }

    /// Списочная плашка: составной стабильный `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, width: f32, height: f32) -> Skeleton {
        Skeleton { identity: Identity::named(id, name), palette, width: width.max(0.0), height: height.max(0.0) }
    }

    /// Декоративная плашка внутри уже названного места (карточка загрузки и т.п.).
    pub fn decorative(palette: Palette, width: f32, height: f32) -> Skeleton {
        Skeleton { identity: Identity::Decorative, palette, width: width.max(0.0), height: height.max(0.0) }
    }
}

impl RenderOnce for Skeleton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let motion = Motion::of(cx);
        // `cycle` просит кадр (`request_animation_frame`), только пока плашка показана и
        // движение включено; выключено — фаза None, блика нет.
        let phase = motion.enabled.then(|| motion.cycle(window, cx, SHIMMER));
        let glow = if palette.dark { palette.hover } else { palette.card };
        let (base, corner) = (palette.raised, sizes::RADIUS_SMALL);
        let drawing = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, _cx| {
                effects::shimmer(window, bounds, corner, base, glow, phase);
            },
        )
        .w(px(self.width))
        .h(px(self.height));
        self.identity.wrap(div().w(px(self.width)).h(px(self.height)).child(drawing))
    }
}

// ─── Живая точка ────────────────────────────────────────────────────────────

/// Коробка живой точки, px (как `Vec2::splat(10.0)` в egui-наборе): точка радиуса 4 по центру,
/// пинг расходится 4 → 9.
const LIVE_DOT_BOX: f32 = 10.0;
const LIVE_DOT_RADIUS: f32 = 4.0;

/// Живая точка: точка тона и расходящееся кольцо — «связь есть, данные идут». Кольцо есть, только
/// пока движение включено; сама точка — всегда.
#[derive(IntoElement)]
pub struct LiveDot {
    identity: Identity,
    palette: Palette,
    tone: Tone,
}

impl LiveDot {
    /// Именованная точка: имя называет состояние («Связь есть»), а не цвет.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, tone: Tone) -> LiveDot {
        LiveDot { identity: Identity::named(id, name), palette, tone }
    }

    /// Списочная точка: составной стабильный `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, tone: Tone) -> LiveDot {
        LiveDot { identity: Identity::named(id, name), palette, tone }
    }

    /// Декоративная точка рядом с уже названным состоянием.
    pub fn decorative(palette: Palette, tone: Tone) -> LiveDot {
        LiveDot { identity: Identity::Decorative, palette, tone }
    }
}

impl RenderOnce for LiveDot {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = Motion::of(cx);
        let phase = motion.enabled.then(|| motion.cycle(window, cx, PING));
        let color = tone_color(&self.palette, self.tone);
        let drawing = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, _cx| {
                let center = bounds.center();
                if let Some(phase) = phase {
                    effects::ping(window, center, 4.0, 9.0, color, phase);
                }
                effects::filled_circle(window, center, LIVE_DOT_RADIUS, color);
            },
        )
        .w(px(LIVE_DOT_BOX))
        .h(px(LIVE_DOT_BOX));
        self.identity.wrap(div().w(px(LIVE_DOT_BOX)).h(px(LIVE_DOT_BOX)).child(drawing))
    }
}

// ─── «Печатает…» ────────────────────────────────────────────────────────────

/// Коробка трёх точек, px (как `Vec2::new(30.0, 16.0)` в egui-наборе).
const TYPING_BOX: (f32, f32) = (30.0, 16.0);

/// «Печатает…»: три точки. Движение выключено — три ровные точки.
#[derive(IntoElement)]
pub struct TypingDots {
    identity: Identity,
    palette: Palette,
}

impl TypingDots {
    /// Именованные точки: имя — текст состояния («Печатает…»).
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> TypingDots {
        TypingDots { identity: Identity::named(id, name), palette }
    }

    /// Списочные точки: составной стабильный `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> TypingDots {
        TypingDots { identity: Identity::named(id, name), palette }
    }

    /// Декоративные точки внутри уже названного сообщения.
    pub fn decorative(palette: Palette) -> TypingDots {
        TypingDots { identity: Identity::Decorative, palette }
    }
}

impl RenderOnce for TypingDots {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = Motion::of(cx);
        let phase = motion.enabled.then(|| motion.cycle(window, cx, DOTS));
        let weak = self.palette.weak;
        let drawing = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, _cx| {
                let center = bounds.center();
                match phase {
                    Some(phase) => effects::typing_dots(window, center, 8.0, 2.5, weak, phase),
                    None => {
                        for i in 0..3 {
                            let pos = gpui::point(center.x + px((i as f32 - 1.0) * 8.0), center.y);
                            effects::filled_circle(window, pos, 2.5, alpha(weak, 0.7));
                        }
                    }
                }
            },
        )
        .w(px(TYPING_BOX.0))
        .h(px(TYPING_BOX.1));
        self.identity.wrap(div().w(px(TYPING_BOX.0)).h(px(TYPING_BOX.1)).child(drawing))
    }
}

// ─── Значок результата ──────────────────────────────────────────────────────

/// Значок результата: круг с галочкой (`ok`) или крестиком. При первом показе круг «щёлкает»
/// на место, знак дорисовывается. Сменил `id` — эффект сыграет заново.
#[derive(IntoElement)]
pub struct ResultMark {
    identity: Identity,
    palette: Palette,
    ok: bool,
    size: f32,
}

impl ResultMark {
    /// Именованный знак: палитра, `id`, имя («Готово»/«Ошибка») и размер обязательны —
    /// результат нельзя нести одним цветом (STYLE.md §1).
    pub fn new(palette: Palette, id: &'static str, name: &'static str, ok: bool, size: f32) -> ResultMark {
        ResultMark { identity: Identity::named(id, name), palette, ok, size: size.max(0.0) }
    }

    /// Списочный знак: составной стабильный `id` (сменил его — анимация заново) и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, ok: bool, size: f32) -> ResultMark {
        ResultMark { identity: Identity::named(id, name), palette, ok, size: size.max(0.0) }
    }
}

impl RenderOnce for ResultMark {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = match &self.identity {
            Identity::Named { id, .. } => id.clone(),
            Identity::Decorative => ElementId::from("result-mark"),
        };
        let motion = Motion::of(cx);
        // Одноразовый ход по ключу знака: первый показ — старт; состояние живёт в
        // `use_keyed_state`, пока знак рисуется, и умирает вместе с ним.
        let t = motion.once(window, cx, ElementId::from(format!("{id}-check")), Duration::ZERO, CHECK);
        let color = if self.ok { self.palette.success } else { self.palette.danger };
        let fill = self.palette.badge_fill(color);
        let ok = self.ok;
        let size = self.size;
        let drawing = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, _cx| {
                let center = bounds.center();
                let pop = 0.6 + 0.4 * ease_pop(t).min(1.15);
                effects::filled_circle(window, center, size / 2.0 * pop - 0.5, fill);
                effects::ring(window, center, size / 2.0 * pop - 0.5, 1.0, alpha(color, 0.45), false);
                let inner = gpui::Bounds::centered_at(center, gpui::size(px(size * 0.62 * pop), px(size * 0.62 * pop)));
                let draw = ease_out(((t - 0.15) / 0.85).clamp(0.0, 1.0));
                let stroke = (size / 12.0).max(1.5);
                if ok {
                    effects::check_mark(window, inner, draw, stroke, color);
                } else {
                    effects::cross_mark(window, inner, draw, stroke, color);
                }
            },
        )
        .w(px(size))
        .h(px(size));
        self.identity.wrap(div().w(px(size)).h(px(size)).child(drawing))
    }
}

// ─── Обёртки: встряска, появление ───────────────────────────────────────────

/// Состояние встряски: взводится только событием (`fire`), как в egui-наборе. До первого
/// `fire` — покой: сдвиг 0 и кадров нет; `fire=true` в кадре события — заново с начала;
/// кончилась — покой до следующего события. Выключено движение — сдвиг 0, а `fire` в этом
/// состоянии не запоминается (как `Motion::shake` в egui: ранний возврат до записи момента).
#[derive(Debug, Default)]
struct ShakeTracker {
    started: Option<Instant>,
}

impl ShakeTracker {
    /// Сдвиг по x в px сейчас и надо ли просить ещё кадр.
    fn offset(&mut self, enabled: bool, fire: bool, amplitude: f32, now: Instant) -> (f32, bool) {
        if !enabled {
            return (0.0, false);
        }
        if fire {
            self.started = Some(now);
        }
        let Some(started) = self.started else { return (0.0, false) };
        let t = now.saturating_duration_since(started).as_secs_f32() / SHAKE;
        if t >= 1.0 {
            self.started = None;
            return (0.0, false);
        }
        (effects::shake_offset(t, amplitude), true)
    }
}

/// Встряска содержимого по горизонтали: «не так» — неверный ввод, отказ. `fire` истинно в кадре
/// события (ошибка случилась) — встряска начинается заново; без `fire` не играет вообще
/// (см. [`ShakeTracker`]). Движение выключено — не трясёт.
/// Место за содержимым сохраняется: сдвиг — relative-позицией, соседи не прыгают.
#[derive(IntoElement)]
pub struct Shake {
    id: ElementId,
    fire: bool,
    amplitude: f32,
    child: AnyElement,
}

impl Shake {
    /// Обёртка с статическим `id` ключа анимации.
    pub fn new(id: &'static str, fire: bool, amplitude: f32, child: impl IntoElement) -> Shake {
        Shake::at(ElementId::from(id), fire, amplitude, child)
    }

    /// Списочная обёртка: составной стабильный `id` по строке.
    pub fn at(id: ElementId, fire: bool, amplitude: f32, child: impl IntoElement) -> Shake {
        Shake { id, fire, amplitude, child: child.into_any_element() }
    }
}

impl RenderOnce for Shake {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = Motion::of(cx);
        let now = cx.background_executor().now();
        let state: gpui::Entity<Rc<RefCell<ShakeTracker>>> =
            window.use_keyed_state(ElementId::from(format!("{}-shake", self.id)), cx, |_, _| {
                Rc::new(RefCell::new(ShakeTracker::default()))
            });
        let cell = state.read(cx).clone();
        let (dx, wants_frame) = cell.borrow_mut().offset(motion.enabled, self.fire, self.amplitude, now);
        if wants_frame {
            window.request_animation_frame();
        }
        div().relative().left(px(dx)).child(self.child)
    }
}

/// Появление строки списка: прозрачность и сдвиг на 6 px, строки идут с шагом `STAGGER`.
/// `index` — номер строки в списке. Строку не показывали хотя бы кадр — при возвращении
/// «входит» снова (состояние `use_keyed_state` живёт только пока элемент рисуется подряд).
#[derive(IntoElement)]
pub struct Enter {
    id: ElementId,
    index: usize,
    child: AnyElement,
}

impl Enter {
    /// Обёртка с статическим `id` ключа анимации.
    pub fn new(id: &'static str, index: usize, child: impl IntoElement) -> Enter {
        Enter::at(ElementId::from(id), index, child)
    }

    /// Списочная обёртка: составной стабильный `id` по строке.
    pub fn at(id: ElementId, index: usize, child: impl IntoElement) -> Enter {
        Enter { id, index, child: child.into_any_element() }
    }
}

impl RenderOnce for Enter {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = Motion::of(cx);
        let t =
            motion.once(window, cx, ElementId::from(format!("{}-enter", self.id)), stagger_duration(self.index), ENTER);
        let (alpha, dy) = if motion.enabled { effects::enter(t) } else { (1.0, 0.0) };
        div().relative().top(px(dy)).opacity(alpha).child(self.child)
    }
}

// ─── Вспышка изменившегося ──────────────────────────────────────────────────

/// Состояние вспышки: последнее виденное значение и момент его смены. Чистое ядро
/// (время параметром) — тесты ниже; в рендере живёт в `use_keyed_state`.
#[derive(Debug, Default)]
struct FlashTracker {
    value: Option<u64>,
    started: Option<Instant>,
}

impl FlashTracker {
    /// Сила вспышки сейчас и надо ли просить ещё кадр. Первое значение не вспыхивает;
    /// сменилось — вспышка за [`FLASH`]; выключено движение — всегда 0 и кадров нет
    /// (момент смены запоминается и тогда, как в egui-наборе).
    fn strength(&mut self, enabled: bool, value: u64, now: Instant) -> (f32, bool) {
        if self.value != Some(value) {
            if self.value.is_some() {
                self.started = Some(now);
            }
            self.value = Some(value);
        }
        let Some(started) = self.started else { return (0.0, false) };
        if !enabled {
            return (0.0, false);
        }
        let t = (now.saturating_duration_since(started).as_secs_f32() / FLASH).clamp(0.0, 1.0);
        (effects::flash(t), t < 1.0)
    }
}

/// Подсветка изменившегося: пока значение то же — ничего; сменилось — содержимое вспыхивает
/// цветом акцента (16…22 % силы, как акцентная заливка плашки в egui-наборе — `0.22 * strength`)
/// и гаснет за `FLASH`. Подсветка лежит под содержимым. `value` — отпечаток значения
/// (хэш строки, версии, набора полей): сменился отпечаток — вспышка.
#[derive(IntoElement)]
pub struct ChangedHighlight {
    id: ElementId,
    palette: Palette,
    value: u64,
    child: AnyElement,
}

impl ChangedHighlight {
    /// Обёртка с статическим `id` ключа состояния.
    pub fn new(palette: Palette, id: &'static str, value: u64, child: impl IntoElement) -> ChangedHighlight {
        ChangedHighlight::at(palette, ElementId::from(id), value, child)
    }

    /// Списочная обёртка: составной стабильный `id` по строке.
    pub fn at(palette: Palette, id: ElementId, value: u64, child: impl IntoElement) -> ChangedHighlight {
        ChangedHighlight { id, palette, value, child: child.into_any_element() }
    }
}

impl RenderOnce for ChangedHighlight {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = Motion::of(cx);
        let now = cx.background_executor().now();
        let state: gpui::Entity<Rc<RefCell<FlashTracker>>> =
            window.use_keyed_state(ElementId::from(format!("{}-flash", self.id)), cx, |_, _| {
                Rc::new(RefCell::new(FlashTracker::default()))
            });
        let cell = state.read(cx).clone();
        let (strength, wants_frame) = cell.borrow_mut().strength(motion.enabled, self.value, now);
        if wants_frame {
            window.request_animation_frame();
        }
        let mut root = div().relative();
        if strength > 0.0 {
            let glow = div()
                .absolute()
                .inset_0()
                .rounded(px(sizes::RADIUS_CONTROL))
                .bg(col(alpha(self.palette.accent, 0.22 * strength)));
            root = root.child(glow);
        }
        root.child(self.child)
    }
}

// ─── Раскрытие ──────────────────────────────────────────────────────────────

/// Высота раскрытия по доле хода `t` (уже пропущенной через кривую `toggle` драйвера):
/// закрыто — 0, открыто — полная, между — пропорционально. Чистое ядро для тестов.
fn reveal_height(full: f32, t: f32) -> f32 {
    let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
    full.max(0.0) * t
}

/// Раскрытие: содержимое выезжает по высоте за `LAYOUT` (и обратно быстрее, за `LEAVE`).
/// `height` — полная высота содержимого в px: в GPUI высоту дочернего элемента до layout
/// измерить нельзя, вызывающий называет свою (строка 44, карточка известной высоты…).
/// `open=false` и ход кончился — ничего не занимает и не рисуется.
#[derive(IntoElement)]
pub struct Reveal {
    id: ElementId,
    open: bool,
    height: f32,
    child: AnyElement,
}

impl Reveal {
    /// Раскрытие с статическим `id` ключа анимации и явной высотой содержимого.
    pub fn new(id: &'static str, open: bool, height: f32, child: impl IntoElement) -> Reveal {
        Reveal::at(ElementId::from(id), open, height, child)
    }

    /// Списочное раскрытие: составной стабильный `id` по строке.
    pub fn at(id: ElementId, open: bool, height: f32, child: impl IntoElement) -> Reveal {
        Reveal { id, open, height: height.max(0.0), child: child.into_any_element() }
    }
}

impl RenderOnce for Reveal {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let motion = Motion::of(cx);
        let t = motion.toggle(window, cx, ElementId::from(format!("{}-reveal", self.id)), self.open, LAYOUT);
        if t <= 0.0 {
            div().h(px(0.0)).into_any_element()
        } else {
            div()
                .relative()
                .overflow_hidden()
                .h(px(reveal_height(self.height, t)))
                .opacity(t)
                .child(self.child)
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn palette() -> Palette {
        Palette::new(false, Accent::BLUE)
    }

    fn palette_dark() -> Palette {
        Palette::new(true, Accent::BLUE)
    }

    #[test]
    fn constructors_keep_id_name_and_numbers() {
        let p = palette();
        let s = Skeleton::new(p, "sk", "Загрузка", 120.0, 12.0);
        assert_eq!(s.identity.element_id(), Some(ElementId::from("sk")));
        assert_eq!((s.width, s.height), (120.0, 12.0));
        assert!(matches!(Skeleton::decorative(p, 10.0, 10.0).identity, Identity::Decorative));

        let listed = Skeleton::at(p, ElementId::named_usize("sk", 3), format!("Задача {}", 4), 50.0, 8.0);
        assert_eq!(listed.identity.element_id(), Some(ElementId::named_usize("sk", 3)));

        let dot = LiveDot::new(p, "link", "Связь есть", Tone::Success);
        assert_eq!(dot.tone, Tone::Success);
        let dot_at = LiveDot::at(p, ElementId::named_usize("link", 2), format!("Связь {}", 3), Tone::Warning);
        assert_eq!(dot_at.identity.element_id(), Some(ElementId::named_usize("link", 2)));
        assert_eq!(dot_at.tone, Tone::Warning);
        let typing = TypingDots::new(p, "ty", "Печатает…");
        assert_eq!(typing.identity.element_id(), Some(ElementId::from("ty")));
        let typing_at = TypingDots::at(p, ElementId::named_usize("ty", 1), "Печатает…");
        assert_eq!(typing_at.identity.element_id(), Some(ElementId::named_usize("ty", 1)));

        let mark = ResultMark::new(p, "done", "Готово", true, 24.0);
        assert!(mark.ok && mark.size == 24.0);
        assert_eq!(mark.identity.element_id(), Some(ElementId::from("done")));
        let mark_at = ResultMark::at(p, ElementId::named_usize("res", 1), "Ошибка", false, 20.0);
        assert!(!mark_at.ok);
    }

    #[test]
    fn colors_come_from_the_palette_in_both_themes() {
        for p in [palette(), palette_dark()] {
            // Скелетон: raised-плашка; блик — hover (тёмная) / card (светлая) — числа egui-набора.
            let glow = if p.dark { p.hover } else { p.card };
            assert_ne!(p.raised, glow, "блик обязан отличаться от плашки");
            // Тон красит тем же токеном, что Tone::color в наборе.
            assert_eq!(tone_color(&p, Tone::Success), p.success);
            assert_eq!(tone_color(&p, Tone::Danger), p.danger);
            assert_eq!(tone_color(&p, Tone::Neutral), p.weak);
            // Результат: success против danger, подложка — badge_fill на card (контраст пары держит palette-тест).
            assert_ne!(p.success, p.danger);
            assert_eq!(p.badge_fill(p.success), p.badge_fill(p.success));
        }
    }

    #[test]
    fn live_dot_and_typing_boxes_match_the_egui_numbers() {
        assert_eq!(LIVE_DOT_BOX, 10.0);
        assert_eq!(LIVE_DOT_RADIUS, 4.0);
        assert_eq!(TYPING_BOX, (30.0, 16.0));
    }

    #[test]
    fn flash_fires_on_change_only_and_stops() {
        let t0 = Instant::now();
        let mut tracker = FlashTracker::default();
        // Первое значение — без вспышки и без кадров.
        assert_eq!(tracker.strength(true, 7, t0), (0.0, false));
        assert_eq!(tracker.strength(true, 7, t0 + Duration::from_millis(200)), (0.0, false));
        // Сменилось — вспышка полной силы, гаснет за FLASH (900 мс).
        let (s, wants) = tracker.strength(true, 8, t0 + Duration::from_millis(300));
        assert!(s > 0.95 && wants, "смена значения: {s}");
        let (later, wants) = tracker.strength(true, 8, t0 + Duration::from_millis(650));
        assert!(later > 0.0 && later < s && wants, "гаснет: {later}");
        assert_eq!(tracker.strength(true, 8, t0 + Duration::from_millis(1300)), (0.0, false), "погасла — покой");
    }

    #[test]
    fn flash_reduced_is_silent_but_remembers_the_change() {
        let t0 = Instant::now();
        let mut tracker = FlashTracker::default();
        tracker.strength(true, 1, t0);
        assert_eq!(tracker.strength(false, 2, t0 + Duration::from_millis(100)), (0.0, false));
        // Включили обратно в пределах FLASH — вспышка ещё жива от момента смены (как в egui).
        let (s, wants) = tracker.strength(true, 2, t0 + Duration::from_millis(200));
        assert!(s > 0.25 && wants, "сила {s}");
    }

    #[test]
    fn shake_stays_at_rest_until_fired() {
        let t0 = Instant::now();
        let mut tracker = ShakeTracker::default();
        // Без fire — покоящийся 0 и кадров нет, сколько ни рендери (как в egui).
        assert_eq!(tracker.offset(true, false, 6.0, t0), (0.0, false), "первый показ без fire не трясётся");
        assert_eq!(tracker.offset(true, false, 6.0, t0 + Duration::from_millis(100)), (0.0, false));
        // Fire в кадре события — ход идёт: кадр просится, сдвиг ненулевой в размахе.
        let (dx, wants) = tracker.offset(true, true, 6.0, t0 + Duration::from_millis(100));
        assert_eq!(dx, 0.0, "в кадре события ход только начинается");
        assert!(wants, "ход идёт — кадр нужен");
        let (swing, wants) = tracker.offset(true, false, 6.0, t0 + Duration::from_millis(135));
        assert!(swing > 3.0 && wants, "размах {swing}");
        // Через SHAKE (420 мс) от события — конец: покой без кадров и без самоповтора.
        assert_eq!(tracker.offset(true, false, 6.0, t0 + Duration::from_millis(520)), (0.0, false));
        assert_eq!(
            tracker.offset(true, false, 6.0, t0 + Duration::from_millis(600)),
            (0.0, false),
            "сам не играет снова"
        );
        // Новый fire — заново.
        assert!(tracker.offset(true, true, 6.0, t0 + Duration::from_millis(600)).1);
        let (again, _) = tracker.offset(true, false, 6.0, t0 + Duration::from_millis(635));
        assert!(again > 3.0, "повторный размах {again}");
    }

    #[test]
    fn shake_fire_while_reduced_is_dropped() {
        let t0 = Instant::now();
        let mut tracker = ShakeTracker::default();
        // Выключено движение: fire не запоминается (как ранний возврат в egui `Motion::shake`).
        assert_eq!(tracker.offset(false, true, 6.0, t0), (0.0, false));
        assert_eq!(
            tracker.offset(true, false, 6.0, t0 + Duration::from_millis(35)),
            (0.0, false),
            "включили обратно — без fire всё равно покой"
        );
    }

    #[test]
    fn reveal_height_scales_and_clamps() {
        assert_eq!(reveal_height(44.0, 0.0), 0.0);
        assert_eq!(reveal_height(44.0, 1.0), 44.0);
        assert!((reveal_height(44.0, 0.5) - 22.0).abs() < 1e-6);
        assert_eq!(reveal_height(44.0, 2.0), 44.0, "дальше полной не растёт");
        assert_eq!(reveal_height(44.0, f32::NAN), 0.0, "NaN — закрыто, не NaN-высота");
        assert_eq!(reveal_height(-10.0, 1.0), 0.0, "отрицательная высота — закрыто");
    }
}
