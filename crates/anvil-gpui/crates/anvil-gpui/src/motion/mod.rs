//! Движение для GPUI: шкала времени и кривые из `docs/MOTION.md`, «меньше движения» из системной
//! настройки Windows.
//!
//! Числа и имена повторяют egui-набор (`crates/anvil-ui/src/motion/`) один в один: пока живы оба
//! набора, расхождение — дефект, его ловит тест `scale_is_documented` ниже.
//!
//! Подмодули (перенос из egui-набора, OpenSpec `gpui-motion-effects`): [`effects`] — чистая
//! математика фаз и рисование в `canvas` (`blink`, `spin_arc`, `settle`, `check_mark`, …),
//! [`machine`] — чистая машина состояний анимированного значка (`Phase`, `Pulse`, `Hold`,
//! `Badge`, `Follow`, `Script`, `Scene`, `Presenter`), [`widgets`] — готовые виджеты
//! (`Skeleton`, `LiveDot`, `TypingDots`, `ResultMark`, `Shake`, `Enter`, `ChangedHighlight`,
//! `Reveal`). Этот файл остаётся шкалой, кривыми, «меньше движения» и драйвером
//! (`MotionDriver` + адаптеры `Motion::{value, toggle, once, cycle}` поверх
//! `request_animation_frame`).
//!
//! Подключение: один раз при старте приложения и при получении окном фокуса (флаг меняют в
//! «Параметрах», в другом окне):
//!
//! ```ignore
//! app.run(|cx| {
//!     anvil_gpui::motion::apply_system_motion(cx);
//!     // … окна …
//! });
//! ```
//!
//! Своих перерисовок модуль не просит: `apply_system_motion` перечитывает флаг Windows не чаще
//! раза в [`RECHECK`] секунд (первый вызов — всегда) и зовёт `App::set_reduce_motion`, а тот
//! перерисовывает окна, только если значение на самом деле сменилось. На кадрах, которые окно и
//! так рисует, его можно звать хоть каждый кадр — дороже станет только проверка времени. Кадры
//! в покое по-прежнему не просят ни `Animation`, ни этот модуль.

pub mod effects;
pub mod machine;
pub mod widgets;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Как часто `apply_system_motion` перечитывает системный флаг.
pub const RECHECK: Duration = Duration::from_secs(3);

// ─── Шкала ───────────────────────────────────────────────────────────────────
// Секунды. Имена, числа и кривые менять только вместе с `docs/MOTION.md` (и egui-набором).

/// Нажатие: круг до 0.97.
pub const PRESS: f32 = 0.09;
/// Подсветка под курсором.
pub const HOVER: f32 = 0.12;
/// Смена состояния, появление диалога и меню.
pub const STATE: f32 = 0.18;
/// Уход: диалог, меню, всплывающее.
pub const LEAVE: f32 = 0.12;
/// Раскрытие баннера, сворачивание круга, ползунок сегментов и вкладок.
pub const LAYOUT: f32 = 0.20;
/// Появление строки списка (прозрачность и сдвиг).
pub const ENTER: f32 = 0.24;
/// Новая точка графика, масштаб, доля полосы.
pub const GRAPH: f32 = 0.30;
/// Встряска после ошибки (затухающие три размаха).
pub const SHAKE: f32 = 0.42;
/// Галочка результата дорисовывается.
pub const CHECK: f32 = 0.38;
/// Вспышка изменившейся строки гаснет.
pub const FLASH: f32 = 0.90;
/// «Подключено»: дымка сгущается в кольцо.
pub const EMPHASIS: f32 = 0.52;
/// Волна после сгущения: задержка волны.
pub const WAVE_DELAY: f32 = 0.42;
/// Волна после сгущения: длина.
pub const WAVE: f32 = 0.60;
/// Оборот дуги при подключении.
pub const SPIN: f32 = 1.0;
/// Оборот дуги переподключения.
pub const SPIN_SLOW: f32 = 1.6;
/// Кольца дымки стягиваются к кругу.
pub const GATHER: f32 = 1.6;
/// Мигание звена цепочки, которое «идёт».
pub const BLINK: f32 = 1.2;
/// Бегущий блик скелетона.
pub const SHIMMER: f32 = 1.5;
/// Живая точка: одно кольцо «пинга» и пауза.
pub const PING: f32 = 1.8;
/// Три точки «печатает»: один цикл.
pub const DOTS: f32 = 1.1;
/// Сдвиг между соседними строками при появлении списком.
pub const STAGGER: f32 = 0.035;
/// Сколько строк списка получают свой сдвиг; остальные появляются вместе с этой.
pub const STAGGER_MAX: usize = 8;

/// Строка шкалы для витрины и документации.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Step {
    pub name: &'static str,
    pub secs: f32,
    /// Кривая по умолчанию.
    pub curve: Curve,
    pub what: &'static str,
}

impl Step {
    /// Длительность ступенью — для `gpui::Animation::new(..)`.
    pub fn duration(&self) -> Duration {
        duration(self.secs)
    }
}

/// Вся шкала таблицей (порядок и тексты — как в `docs/MOTION.md` и egui-наборе).
pub const SCALE: &[Step] = &[
    Step { name: "PRESS", secs: PRESS, curve: Curve::Out, what: "нажатие: до 0.97" },
    Step { name: "HOVER", secs: HOVER, curve: Curve::Out, what: "подсветка под курсором" },
    Step {
        name: "STATE", secs: STATE, curve: Curve::Out, what: "смена состояния, диалог, меню"
    },
    Step {
        name: "LEAVE", secs: LEAVE, curve: Curve::In, what: "уход диалога, меню, всплывающего"
    },
    Step {
        name: "LAYOUT", secs: LAYOUT, curve: Curve::Out, what: "баннер, сворачивание, ползунок вкладок"
    },
    Step { name: "ENTER", secs: ENTER, curve: Curve::Out, what: "появление строки списка" },
    Step {
        name: "GRAPH", secs: GRAPH, curve: Curve::Out, what: "новая точка графика, масштаб"
    },
    Step { name: "SHAKE", secs: SHAKE, curve: Curve::Linear, what: "встряска при ошибке" },
    Step { name: "CHECK", secs: CHECK, curve: Curve::Pop, what: "галочка результата" },
    Step { name: "FLASH", secs: FLASH, curve: Curve::Out, what: "вспышка изменившегося" },
    Step {
        name: "EMPHASIS", secs: EMPHASIS, curve: Curve::Out, what: "«Подключено»: дымка в кольцо"
    },
    Step { name: "WAVE", secs: WAVE, curve: Curve::Out, what: "волна после «Подключено»" },
    Step { name: "SPIN", secs: SPIN, curve: Curve::Linear, what: "оборот дуги ожидания" },
    Step {
        name: "SPIN_SLOW", secs: SPIN_SLOW, curve: Curve::Linear, what: "оборот дуги переподключения"
    },
    Step { name: "GATHER", secs: GATHER, curve: Curve::Standard, what: "кольца стягиваются" },
    Step { name: "BLINK", secs: BLINK, curve: Curve::Standard, what: "мигание звена «идёт»" },
    Step { name: "SHIMMER", secs: SHIMMER, curve: Curve::Linear, what: "блик скелетона" },
    Step { name: "PING", secs: PING, curve: Curve::Out, what: "кольцо живой точки" },
    Step { name: "DOTS", secs: DOTS, curve: Curve::Standard, what: "точки «печатает»" },
];

/// Длительность в секундах шкалы → `Duration` для `gpui::Animation`.
pub fn duration(secs: f32) -> Duration {
    Duration::from_secs_f32(secs.max(0.0))
}

/// Задержка появления строки `index`: шаг [`STAGGER`], не дальше [`STAGGER_MAX`] строк.
pub fn stagger(index: usize) -> f32 {
    index.min(STAGGER_MAX) as f32 * STAGGER
}

/// [`stagger`] как `Duration` — задержка анимации появления строки.
pub fn stagger_duration(index: usize) -> Duration {
    duration(stagger(index))
}

// ─── Кривые ──────────────────────────────────────────────────────────────────

/// Кубическая кривая Безье `cubic-bezier(x1, y1, x2, y2)` по доле времени `t`.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t == 0.0 || t == 1.0 {
        return t;
    }
    let curve = |a: f32, b: f32, s: f32| {
        let u = 1.0 - s;
        3.0 * u * u * s * a + 3.0 * u * s * s * b + s * s * s
    };
    // Найти параметр s, при котором x(s) = t: делением пополам — кривая по x монотонна.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if curve(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, (lo + hi) / 2.0)
}

/// Приход: быстро и мягкое торможение. `cubic-bezier(0.16, 1, 0.3, 1)`.
pub fn ease_out(t: f32) -> f32 {
    bezier(0.16, 1.0, 0.3, 1.0, t)
}

/// Уход: разгон и резкий конец. `cubic-bezier(0.7, 0, 0.84, 0)`.
pub fn ease_in(t: f32) -> f32 {
    bezier(0.7, 0.0, 0.84, 0.0, t)
}

/// Туда и обратно внутри одного цикла. `cubic-bezier(0.4, 0, 0.2, 1)`.
pub fn ease_standard(t: f32) -> f32 {
    bezier(0.4, 0.0, 0.2, 1.0, t)
}

/// Приход с лёгким перелётом (до ~1.1) и возвратом. `cubic-bezier(0.34, 1.56, 0.64, 1)`.
/// Не для постоянных переходов — только для одного акцента.
pub fn ease_pop(t: f32) -> f32 {
    bezier(0.34, 1.56, 0.64, 1.0, t)
}

/// Без ускорения: вращение, бегущий блик.
pub fn linear(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

/// Кривая по имени — чтобы передавать её параметром и показывать в витрине.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Curve {
    Out,
    In,
    Standard,
    Pop,
    Linear,
}

impl Curve {
    pub const ALL: [Curve; 5] = [Curve::Out, Curve::In, Curve::Standard, Curve::Pop, Curve::Linear];

    pub fn at(self, t: f32) -> f32 {
        match self {
            Curve::Out => ease_out(t),
            Curve::In => ease_in(t),
            Curve::Standard => ease_standard(t),
            Curve::Pop => ease_pop(t),
            Curve::Linear => linear(t),
        }
    }

    /// Имя для витрины и документации.
    pub fn name(self) -> &'static str {
        match self {
            Curve::Out => "ease_out",
            Curve::In => "ease_in",
            Curve::Standard => "ease_standard",
            Curve::Pop => "ease_pop",
            Curve::Linear => "linear",
        }
    }
}

/// Одноразовая анимация GPUI по шкале: длительность `secs`, кривая `curve`.
/// GPUI сам уважает уменьшенное движение: при `cx.reduce_motion()` одноразовая анимация
/// сразу даёт конечное состояние и кадров не просит.
pub fn animation(secs: f32, curve: Curve) -> gpui::Animation {
    gpui::Animation::new(duration(secs)).with_easing(move |t| curve.at(t))
}

/// Бесконечная анимация GPUI по шкале, синфазная с остальными повторяющимися
/// (общий такт `synced_animation_epoch`). Просить её имеет смысл, только пока идёт
/// процесс; при уменьшенном движении GPUI держит начальное состояние без кадров.
pub fn repeat_synced_animation(secs: f32, curve: Curve) -> gpui::Animation {
    animation(secs, curve).repeat_synced()
}

// ─── «Меньше движения» ───────────────────────────────────────────────────────

/// Включена ли анимация в Windows («Показывать анимацию»). Не спросить — включена.
#[cfg(windows)]
pub fn animations_enabled() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let mut on: i32 = 1;
    // SAFETY: для SPI_GETCLIENTAREAANIMATION `pvparam` — указатель на BOOL (i32) на стеке.
    let asked = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
    asked == 0 || on != 0
}

/// Вне Windows системный флаг пока не читаем: анимация включена, решение — за своей
/// настройкой программы через `App::set_reduce_motion`.
#[cfg(not(windows))]
pub fn animations_enabled() -> bool {
    true
}

/// Просит ли система «меньше движения» прямо сейчас (без ручной настройки программы).
pub fn system_reduced_motion() -> bool {
    !animations_enabled()
}

/// Состояние чтения флага: последний системный ответ и момент чтения.
/// Живёт в глобальном состоянии GPUI, создаётся первым вызовом `apply_system_motion`.
#[derive(Default)]
struct MotionState {
    reduced: bool,
    /// Ручная настройка программы ([`set_reduced`]): старше системного флага,
    /// пока задана; `None` — решает система, как до ручного сеттера.
    manual: Option<bool>,
    checked_at: Option<Instant>,
    /// Общий ноль циклов драйвера (`Motion::cycle`): первый вызов ставит точку,
    /// дальше все циклы приложения синфазны, как у `repeat_synced` GPUI.
    cycle_epoch: Option<Instant>,
}

impl gpui::Global for MotionState {}

/// Перечитать ли флаг сейчас: ни разу не читали или прошло не меньше [`RECHECK`].
fn recheck(checked_at: Option<Instant>, now: Instant) -> bool {
    checked_at.is_none_or(|at| now.duration_since(at) >= RECHECK)
}

/// Применить системное «меньше движения» к приложению: прочитать флаг Windows
/// «Показывать анимацию» (`SPI_GETCLIENTAREAANIMATION`; вне Windows — включено) и
/// поставить `cx.set_reduce_motion(..)`. Повторные вызовы чаще раза в [`RECHECK`]
/// флаг не перечитывают. Звать при старте и при получении окном фокуса; лишних
/// перерисовок не даёт — `set_reduce_motion` просыпается, только если значение сменилось.
pub fn apply_system_motion(cx: &mut gpui::App) {
    apply_system_motion_inner(cx, false);
}

/// То же, но флаг перечитывается сейчас же, без троттлинга [`RECHECK`].
/// Для явного «окно только что получило фокус».
pub fn apply_system_motion_now(cx: &mut gpui::App) {
    apply_system_motion_inner(cx, true);
}

fn apply_system_motion_inner(cx: &mut gpui::App, force: bool) {
    let now = Instant::now();
    let reduced = {
        let state = cx.default_global::<MotionState>();
        if force || recheck(state.checked_at, now) {
            state.reduced = system_reduced_motion();
            state.checked_at = Some(now);
        }
        resolve_reduced(state.manual, state.reduced)
    };
    cx.set_reduce_motion(reduced);
}

/// Итоговое «меньше движения»: ручная настройка программы старше системного флага.
pub fn resolve_reduced(manual: Option<bool>, system: bool) -> bool {
    manual.unwrap_or(system)
}

/// Ручная настройка движения сейчас, если программа её задавала ([`set_reduced`]).
pub fn reduced_override(cx: &gpui::App) -> Option<bool> {
    if cx.has_global::<MotionState>() { cx.global::<MotionState>().manual } else { None }
}

/// Поставить «меньше движения» вручную: старше системного флага — перечитывания
/// системы ([`apply_system_motion`]/[`apply_system_motion_now`]) его больше не
/// меняют, пока не снимут ([`clear_reduced`]). Сюда же сворачивается
/// [`Motion::of`]: драйверы длины анимаций останавливаются сразу, без кадров.
pub fn set_reduced(cx: &mut gpui::App, reduced: bool) {
    cx.default_global::<MotionState>().manual = Some(reduced);
    cx.set_reduce_motion(reduced);
}

/// Снять ручную настройку: движение снова решает системный флаг (перечитывается сейчас).
pub fn clear_reduced(cx: &mut gpui::App) {
    cx.default_global::<MotionState>().manual = None;
    apply_system_motion_now(cx);
}

/// Флаг «анимация включена» с дешёвым перечитыванием — порт
/// `motion::pref::MotionPref` из `anvil-ui`: флаг ОС читается при создании, при
/// получении окном фокуса и не чаще раза в [`RECHECK`]. Предназначен для вида,
/// который сам следит за фокусом своего окна; приложению целиком достаточно
/// глобального [`apply_system_motion`] (та же троттлинг-логика в `MotionState`).
/// Фокус передаёт вызывающий (`focused`): у `App` активного окна нет, в отличие
/// от `egui::Context` в исходнике.
#[derive(Debug, Clone)]
pub struct MotionPref {
    enabled: bool,
    checked_at: Instant,
    focused: bool,
}

impl MotionPref {
    /// Создать с текущим системным флагом ([`animations_enabled`]).
    pub fn new() -> MotionPref {
        MotionPref { enabled: animations_enabled(), checked_at: Instant::now(), focused: true }
    }

    /// Флаг на этот кадр: `focused` — активно ли окно сейчас. Перечитает флаг
    /// при возврате фокуса или если прошло не меньше [`RECHECK`], иначе отдаёт
    /// последнее прочитанное значение.
    pub fn enabled(&mut self, focused: bool) -> bool {
        let gained = focused && !self.focused;
        self.focused = focused;
        if pref_recheck(gained, self.checked_at.elapsed()) {
            self.enabled = animations_enabled();
            self.checked_at = Instant::now();
        }
        self.enabled
    }

    /// Последнее прочитанное значение без перечитывания.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

impl Default for MotionPref {
    fn default() -> MotionPref {
        MotionPref::new()
    }
}

/// Перечитать ли флаг: окно только что получило фокус или давно не смотрели.
fn pref_recheck(focus_gained: bool, since: Duration) -> bool {
    focus_gained || since >= RECHECK
}

/// Включено ли движение сейчас (системное и ручная настройка программы уже сведены
/// GPUI в `App::reduce_motion` — отдельно их здесь не держим; ручная старше системной
/// держится в [`MotionState`] через [`set_reduced`]/[`clear_reduced`], а не в GPUI).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Motion {
    pub enabled: bool,
}

impl Default for Motion {
    fn default() -> Self {
        Motion { enabled: true }
    }
}

impl Motion {
    /// Текущее состояние приложения: ручная настройка ([`set_reduced`]) старше
    /// флага GPUI, в который её же и поставили, — на случай, если флаг трогали мимо.
    pub fn of(cx: &gpui::App) -> Motion {
        Motion { enabled: !Motion::reduced(cx) }
    }

    /// Просит ли приложение «меньше движения» сейчас (ручная старше системной).
    pub fn reduced(cx: &gpui::App) -> bool {
        resolve_reduced(reduced_override(cx), cx.reduce_motion())
    }
}

// ─── Драйвер ─────────────────────────────────────────────────────────────────
// Общий ход для тех случаев, где `with_animation`/`with_spring` не хватает:
// значение держится в состоянии, цель меняется на лету (старт — от показанного,
// без скачка), а кадр просится, только пока ход идёт. Ядро чистое (время —
// параметром `now`), поверх него — адаптеры `Motion::value/toggle/once/cycle`
// для рендера: состояние живёт в `Window::use_keyed_state` по ключу вызывающего,
// кадр просит `Window::request_animation_frame`, только пока `Tick::wants_frame`.

/// Один кадр драйвера: значение сейчас и надо ли просить следующий кадр.
/// В покое и при выключенном движении `wants_frame` всегда ложен.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tick {
    pub value: f32,
    /// Просить ли ещё кадр: ход ещё идёт (цель не достигнута либо цикл спрашивают).
    pub wants_frame: bool,
}

/// Состояние одного анимируемого значения: откуда едем, куда и с какого момента.
/// Один драйвер — одно значение; несколько значений в виде — по драйверу на каждое
/// (в рендере — свой ключ `use_keyed_state`, см. адаптеры `Motion` ниже).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionDriver {
    from: f32,
    to: f32,
    secs: f32,
    curve: Curve,
    started: Option<Instant>,
    once_started: Option<Instant>,
    once_done: bool,
}

impl Default for MotionDriver {
    /// Драйвер в покое на нуле.
    fn default() -> Self {
        MotionDriver::new(0.0)
    }
}

impl MotionDriver {
    /// Драйвер в покое на `initial`: первый вызов с той же целью кадров не просит.
    pub fn new(initial: f32) -> MotionDriver {
        MotionDriver {
            from: initial,
            to: initial,
            secs: 0.0,
            curve: Curve::Out,
            started: None,
            once_started: None,
            once_done: false,
        }
    }

    /// Встать сразу на `value` в покое (новый эпизод: смена ключа, пересоздание).
    pub fn reset(&mut self, value: f32) {
        *self = MotionDriver::new(value);
    }

    /// Что показывает драйвер в момент `now`, ничего не меняя.
    pub fn shown_at(&self, now: Instant) -> f32 {
        let Some(started) = self.started else { return self.to };
        if self.secs <= 0.0 || !self.secs.is_finite() {
            return self.to;
        }
        let t = (now.saturating_duration_since(started).as_secs_f32() / self.secs).clamp(0.0, 1.0);
        self.from + (self.to - self.from) * self.curve.at(t)
    }

    /// Дошёл ли ход значения до цели к моменту `now` (в покое — да).
    pub fn at_rest_at(&self, now: Instant) -> bool {
        let Some(started) = self.started else { return true };
        // Сравнение в секундах f32, не Duration: from_secs_f32(0.3) — это
        // 300.000012 мс, и приход ровно на 300-й мс иначе ещё не покой.
        self.secs <= 0.0 || !self.secs.is_finite() || now.saturating_duration_since(started).as_secs_f32() >= self.secs
    }

    /// Плавное значение к цели `target` за `secs` кривой `curve` — как `Motion::value`
    /// в egui-наборе, но со своим состоянием: смена цели посреди хода стартует с
    /// показанного сейчас, поэтому скачка нет. Та же цель ход не перезапускает.
    /// Выключено движение или `secs` не положителен — сразу цель и кадров нет.
    pub fn value(&mut self, motion: Motion, target: f32, secs: f32, curve: Curve, now: Instant) -> Tick {
        if !motion.enabled || secs <= 0.0 || !secs.is_finite() {
            self.from = target;
            self.to = target;
            self.secs = secs;
            self.curve = curve;
            self.started = None;
            return Tick { value: target, wants_frame: false };
        }
        if target != self.to {
            self.from = self.shown_at(now);
            self.to = target;
            self.secs = secs;
            self.curve = curve;
            self.started = Some(now);
        }
        Tick { value: self.shown_at(now), wants_frame: !self.at_rest_at(now) }
    }

    /// Доля 0..1 к `on`: приход — за `secs` кривой прихода, уход — за [`LEAVE`]
    /// обратным ходом, как `Motion::toggle` в egui-наборе; реверс на лету без скачка.
    pub fn toggle(&mut self, motion: Motion, on: bool, secs: f32, now: Instant) -> Tick {
        if on { self.value(motion, 1.0, secs, Curve::Out, now) } else { self.value(motion, 0.0, LEAVE, Curve::In, now) }
    }

    /// Доля 0..1 одноразового хода: первый вызов — старт, дальше `delay` и `secs`
    /// (сырая доля, кривую накладывает вызывающий, как `once` в egui-наборе).
    /// Кадры просит, только пока доля меньше 1; в покое после конца — молча 1.
    /// Повторный ход — [`restart_once`](MotionDriver::restart_once) или новый драйвер.
    /// Выключено движение — сразу 1 и кадров нет.
    pub fn once(&mut self, motion: Motion, delay: Duration, secs: f32, now: Instant) -> Tick {
        if !motion.enabled || secs <= 0.0 || !secs.is_finite() {
            self.once_started = Some(now);
            self.once_done = true;
            return Tick { value: 1.0, wants_frame: false };
        }
        if self.once_done {
            return Tick { value: 1.0, wants_frame: false };
        }
        let started = *self.once_started.get_or_insert(now);
        let t = ((now.saturating_duration_since(started).as_secs_f32() - delay.as_secs_f32()) / secs).clamp(0.0, 1.0);
        if t >= 1.0 {
            self.once_done = true;
        }
        Tick { value: t, wants_frame: t < 1.0 }
    }

    /// Сыграть одноразовый ход ([`once`](MotionDriver::once)) заново.
    pub fn restart_once(&mut self) {
        self.once_started = None;
        self.once_done = false;
    }

    /// Фаза бесконечного цикла длиной `period` от общей точки `epoch`: 0..1.
    /// Кадры просит, только пока её спрашивают при включённом движении (ушёл процесс —
    /// спрашивать перестали — кадр больше не нужен); выключено — неподвижно 0 и кадров нет.
    /// Период не положителен — тоже 0 без кадров.
    pub fn cycle(&self, motion: Motion, epoch: Instant, period: f32, now: Instant) -> Tick {
        if !motion.enabled || period <= 0.0 || !period.is_finite() {
            return Tick { value: 0.0, wants_frame: false };
        }
        // Остаток в целых наносекундах, как синфазная анимация GPUI: точно и после долгой работы.
        let elapsed = now.saturating_duration_since(epoch).as_nanos();
        let period_ns = duration(period).as_nanos();
        let phase = if period_ns == 0 { 0.0 } else { (elapsed % period_ns) as f32 / period_ns as f32 };
        Tick { value: phase, wants_frame: true }
    }
}

impl Motion {
    /// Состояние драйвера по ключу `id` (живёт, пока элемент рисуется в соседних кадрах;
    /// ключ должен быть уникален на каждое своё значение). Первый показ — сразу на цели.
    fn driver_cell(
        window: &mut gpui::Window,
        cx: &mut gpui::App,
        id: gpui::ElementId,
        initial: MotionDriver,
    ) -> Rc<RefCell<MotionDriver>> {
        let state: gpui::Entity<Rc<RefCell<MotionDriver>>> =
            window.use_keyed_state(id, cx, |_, _| Rc::new(RefCell::new(initial)));
        state.read(cx).clone()
    }

    /// Плавное значение в рендере: состояние по ключу `id`, цель `target` за `secs`;
    /// смена цели на лету — от показанного, без скачка. Кадр просит (`request_animation_frame`),
    /// только пока ход идёт; в покое и при выключенном движении — сразу цель и кадров нет.
    ///
    /// ```ignore
    /// let x = Motion::of(cx).value(window, cx, "thumb", target, motion::STATE, Curve::Out);
    /// ```
    pub fn value(
        &self,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
        id: impl Into<gpui::ElementId>,
        target: f32,
        secs: f32,
        curve: Curve,
    ) -> f32 {
        let now = cx.background_executor().now();
        let cell = Self::driver_cell(window, cx, id.into(), MotionDriver::new(target));
        let tick = cell.borrow_mut().value(*self, target, secs, curve, now);
        if tick.wants_frame {
            window.request_animation_frame();
        }
        tick.value
    }

    /// Доля 0..1 в рендере к `on` (приход за `secs`, уход за [`LEAVE`], реверс без скачка).
    /// Состояние по ключу `id` стартует с 0; кадр — только пока доля движется.
    pub fn toggle(
        &self,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
        id: impl Into<gpui::ElementId>,
        on: bool,
        secs: f32,
    ) -> f32 {
        let now = cx.background_executor().now();
        let cell = Self::driver_cell(window, cx, id.into(), MotionDriver::new(0.0));
        let tick = cell.borrow_mut().toggle(*self, on, secs, now);
        if tick.wants_frame {
            window.request_animation_frame();
        }
        tick.value
    }

    /// Одноразовый ход в рендере по ключу `id`: первый показ — старт, дальше доля 0..1
    /// за `delay` + `secs` (кривую накладывает вызывающий). Кадр — только пока идёт;
    /// сыграл — молча 1 в покое. Повтор — [`restart_this_once`](Motion::restart_this_once).
    pub fn once(
        &self,
        window: &mut gpui::Window,
        cx: &mut gpui::App,
        id: impl Into<gpui::ElementId>,
        delay: Duration,
        secs: f32,
    ) -> f32 {
        let now = cx.background_executor().now();
        let cell = Self::driver_cell(window, cx, id.into(), MotionDriver::default());
        let tick = cell.borrow_mut().once(*self, delay, secs, now);
        if tick.wants_frame {
            window.request_animation_frame();
        }
        tick.value
    }

    /// Сыграть ход [`once`](Motion::once) по ключу `id` заново.
    pub fn restart_this_once(&self, window: &mut gpui::Window, cx: &mut gpui::App, id: impl Into<gpui::ElementId>) {
        let cell = Self::driver_cell(window, cx, id.into(), MotionDriver::default());
        cell.borrow_mut().restart_once();
    }

    /// Фаза цикла в рендере: период `period`, фаза от общей точки приложения
    /// (ставит первый вызов цикла), поэтому циклы синфазны. Кадр просит, пока цикл
    /// спрашивают при включённом движении; при выключенном — 0 и кадров нет.
    pub fn cycle(&self, window: &mut gpui::Window, cx: &mut gpui::App, period: f32) -> f32 {
        let now = cx.background_executor().now();
        let epoch = {
            let state = cx.default_global::<MotionState>();
            *state.cycle_epoch.get_or_insert(now)
        };
        let tick = MotionDriver::default().cycle(*self, epoch, period, now);
        if tick.wants_frame {
            window.request_animation_frame();
        }
        tick.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Каждая константа шкалы описана в `docs/MOTION.md` — чтобы описание не отставало от кода.
    #[test]
    fn scale_is_documented() {
        let doc = include_str!("../../../../../../docs/MOTION.md");
        for step in SCALE {
            assert!(doc.contains(&format!("`{}`", step.name)), "в docs/MOTION.md нет `{}`", step.name);
        }
        assert_eq!(SCALE.len(), 19, "в шкале ровно 19 ступеней");
    }

    #[test]
    fn scale_numbers_match_motion_md() {
        let ms: Vec<f32> = SCALE.iter().map(|s| s.secs * 1000.0).collect();
        assert_eq!(
            ms,
            [
                90.0, 120.0, 180.0, 120.0, 200.0, 240.0, 300.0, 420.0, 380.0, 900.0, 520.0, 600.0, 1000.0, 1600.0,
                1600.0, 1200.0, 1500.0, 1800.0, 1100.0
            ]
        );
        assert_eq!(WAVE_DELAY, 0.42);
        assert_eq!(STAGGER, 0.035);
        assert_eq!(STAGGER_MAX, 8);
    }

    #[test]
    fn stagger_caps_at_max() {
        assert_eq!(stagger(0), 0.0);
        assert_eq!(stagger(1), STAGGER);
        assert_eq!(stagger(STAGGER_MAX), STAGGER_MAX as f32 * STAGGER);
        assert_eq!(stagger(100), stagger(STAGGER_MAX));
        // Из f32 выходит 280.000001 мс — сравниваем миллисекунды, а не точный Duration.
        assert_eq!(stagger_duration(100).as_millis(), 280);
    }

    #[test]
    fn curves_start_and_end_in_place() {
        for curve in Curve::ALL {
            assert_eq!(curve.at(0.0), 0.0, "{}", curve.name());
            assert_eq!(curve.at(1.0), 1.0, "{}", curve.name());
        }
        assert!(ease_out(0.25) > 0.6, "{}", ease_out(0.25));
        assert!(ease_in(0.5) < 0.2, "{}", ease_in(0.5));
        let peak = (1..100).map(|i| ease_pop(i as f32 / 100.0)).fold(0.0f32, f32::max);
        assert!((1.02..1.2).contains(&peak), "перелёт {peak}");
    }

    #[test]
    fn manual_reduced_is_older_than_system() {
        // Ручная настройка старше системного флага в обе стороны; без неё решает система.
        assert!(resolve_reduced(Some(true), false), "ручное «меньше» бьёт включённую систему");
        assert!(!resolve_reduced(Some(false), true), "ручное «включить» бьёт выключенную систему");
        assert!(resolve_reduced(None, true) && !resolve_reduced(None, false), "без ручной — как система");
    }

    #[test]
    fn recheck_throttles_system_reads() {
        let now = Instant::now();
        assert!(recheck(None, now), "первый раз — всегда читать");
        assert!(!recheck(Some(now), now), "только что читали");
        assert!(recheck(Some(now), now + RECHECK), "прошло не меньше RECHECK");
    }

    #[test]
    fn manual_reduced_wins_over_system() {
        // Ручной сеттер (Some) старше системного в обе стороны; без него — система.
        assert!(resolve_reduced(Some(true), false));
        assert!(!resolve_reduced(Some(false), true));
        assert!(resolve_reduced(None, true));
        assert!(!resolve_reduced(None, false));
        // Драйвер с ручным «выключено» при системно включённом движении — мгновенно и без кадров.
        let mut driver = MotionDriver::new(0.0);
        let manual_off = Motion { enabled: !resolve_reduced(Some(true), false) };
        assert_eq!(
            driver.value(manual_off, 1.0, GRAPH, Curve::Out, Instant::now()),
            Tick { value: 1.0, wants_frame: false }
        );
    }

    #[test]
    fn flag_is_readable() {
        // На машине разработчика — как в Windows; главное, что вызов не падает.
        let _ = animations_enabled();
    }

    /// Порт теста `anvil-ui::motion::pref`: перечитывание на фокусе и по времени.
    #[test]
    fn motion_pref_rechecks_on_focus_and_then() {
        assert!(pref_recheck(true, Duration::ZERO), "вернулись в окно — могли поменять в «Параметрах»");
        assert!(pref_recheck(false, RECHECK));
        assert!(!pref_recheck(false, Duration::from_millis(100)), "не на каждом кадре");
        let mut pref = MotionPref::new();
        assert_eq!(pref.enabled(true), pref.is_enabled(), "свежесозданный флаг читается без перечитывания");
        assert_eq!(MotionPref::default().is_enabled(), animations_enabled());
    }

    // ─── Драйвер ─────────────────────────────────────────────────────────────

    fn on() -> Motion {
        Motion { enabled: true }
    }

    fn off() -> Motion {
        Motion { enabled: false }
    }

    #[test]
    fn driver_once_asks_frames_until_done_then_stops() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::default();

        let start = driver.once(on(), Duration::ZERO, EMPHASIS, at(0));
        assert_eq!(start.value, 0.0);
        assert!(start.wants_frame, "ход идёт — кадр нужен");

        let mid = driver.once(on(), Duration::ZERO, EMPHASIS, at(200));
        assert!(mid.value > 0.0 && mid.value < 1.0, "{}", mid.value);
        assert!(mid.wants_frame);

        let end = driver.once(on(), Duration::ZERO, EMPHASIS, at(520));
        assert_eq!(end.value, 1.0);
        assert!(!end.wants_frame, "сыграл — в покое кадров нет");

        let rest = driver.once(on(), Duration::ZERO, EMPHASIS, at(5000));
        assert_eq!(rest, Tick { value: 1.0, wants_frame: false }, "в покое молча держит конец");
    }

    #[test]
    fn driver_once_delay_holds_start_and_reduced_is_instant() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::default();

        assert_eq!(driver.once(on(), duration(WAVE_DELAY), WAVE, at(0)).value, 0.0, "в задержке — ещё старт");
        let mid = driver.once(on(), duration(WAVE_DELAY), WAVE, at(420 + 300)).value;
        assert!((mid - 0.5).abs() < 1e-6, "середина хода после задержки: {mid}");

        let mut reduced = MotionDriver::default();
        assert_eq!(
            reduced.once(off(), duration(WAVE_DELAY), WAVE, at(0)),
            Tick { value: 1.0, wants_frame: false },
            "выключено — сразу конец, без кадров"
        );
    }

    #[test]
    fn driver_once_replays_after_restart() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::default();
        driver.once(on(), Duration::ZERO, STATE, at(0));
        assert_eq!(driver.once(on(), Duration::ZERO, STATE, at(1000)).value, 1.0);

        driver.restart_once();
        let again = driver.once(on(), Duration::ZERO, STATE, at(1000));
        assert_eq!(again.value, 0.0, "перезапуск — снова с начала");
        assert!(again.wants_frame);
    }

    #[test]
    fn driver_cycle_asks_frames_while_asked_and_stops_on_reduced() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let driver = MotionDriver::default();

        let quarter = driver.cycle(on(), t0, SPIN, at(250));
        assert_eq!(quarter.value, 0.25);
        assert!(quarter.wants_frame, "цикл спрашивают — кадр нужен каждый проход");

        let wrapped = driver.cycle(on(), t0, SPIN, at(1250));
        assert_eq!(wrapped.value, 0.25, "фаза завернулась по кругу");
        assert!(wrapped.wants_frame);

        assert_eq!(
            driver.cycle(off(), t0, SPIN, at(250)),
            Tick { value: 0.0, wants_frame: false },
            "выключено — стоит и кадров не просит"
        );
        assert_eq!(
            driver.cycle(on(), t0, 0.0, at(250)),
            Tick { value: 0.0, wants_frame: false },
            "нулевой период — не крутимся вхолостую"
        );
    }

    #[test]
    fn driver_value_at_rest_asks_no_frames() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::new(0.5);

        assert_eq!(
            driver.value(on(), 0.5, GRAPH, Curve::Out, at(0)),
            Tick { value: 0.5, wants_frame: false },
            "цель уже показана — хода нет"
        );

        let start = driver.value(on(), 1.0, GRAPH, Curve::Out, at(0));
        assert!(start.wants_frame, "цель сменилась — ход идёт");
        let end = driver.value(on(), 1.0, GRAPH, Curve::Out, at(300));
        assert_eq!(end, Tick { value: 1.0, wants_frame: false }, "дошёл — покой");
        assert_eq!(
            driver.value(on(), 1.0, GRAPH, Curve::Out, at(5000)),
            Tick { value: 1.0, wants_frame: false },
            "в покое кадров не просит"
        );
        assert!(driver.at_rest_at(at(5000)));
    }

    #[test]
    fn driver_value_reversal_has_no_jump() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::new(0.0);
        driver.value(on(), 1.0, STATE, Curve::Out, at(0));

        let shown = driver.shown_at(at(90));
        assert!(shown > 0.0 && shown < 1.0, "середина хода: {shown}");
        let reversed = driver.value(on(), 0.0, LEAVE, Curve::In, at(90));
        assert_eq!(reversed.value, shown, "смена цели — от показанного, без скачка");
        assert!(reversed.wants_frame, "обратный ход идёт");

        let later = driver.value(on(), 0.0, LEAVE, Curve::In, at(150));
        assert!(later.value < shown && later.value > 0.0, "идёт назад: {}", later.value);
        let end = driver.value(on(), 0.0, LEAVE, Curve::In, at(90 + 120));
        assert_eq!(end, Tick { value: 0.0, wants_frame: false }, "обратно дошёл — покой");
    }

    #[test]
    fn driver_toggle_changes_direction_without_jump_and_stops() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::new(0.0);

        assert_eq!(
            driver.toggle(on(), false, STATE, at(0)),
            Tick { value: 0.0, wants_frame: false },
            "уже выключено — покой"
        );
        let opening = driver.toggle(on(), true, STATE, at(0));
        assert!(opening.wants_frame);
        let shown = driver.shown_at(at(60));
        assert!(shown > 0.0 && shown < 1.0, "открывается: {shown}");

        let closing = driver.toggle(on(), false, STATE, at(60));
        assert_eq!(closing.value, shown, "закрытие с той же точки — без скачка");
        assert!(closing.wants_frame);
        let closed = driver.toggle(on(), false, STATE, at(60 + 120));
        assert_eq!(closed, Tick { value: 0.0, wants_frame: false }, "уход за LEAVE кончился — покой");

        let reopened = driver.toggle(on(), true, STATE, at(1000));
        assert_eq!(reopened.value, 0.0, "повторное открытие — с нуля");
        assert!(reopened.wants_frame);
    }

    #[test]
    fn driver_reduced_value_is_instant_and_still() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut driver = MotionDriver::new(0.0);
        driver.value(on(), 1.0, GRAPH, Curve::Out, at(0));
        assert!(driver.shown_at(at(50)) > 0.0, "ход шёл");

        assert_eq!(
            driver.value(off(), 1.0, GRAPH, Curve::Out, at(50)),
            Tick { value: 1.0, wants_frame: false },
            "выключено посреди хода — сразу цель"
        );
        assert_eq!(driver.shown_at(at(60)), 1.0, "и стоит на цели");
        assert_eq!(
            driver.value(on(), 1.0, GRAPH, Curve::Out, at(70)),
            Tick { value: 1.0, wants_frame: false },
            "включение обратно ход не возобновляет — уже на цели"
        );
    }

    #[test]
    fn driver_degenerate_durations_are_instant_and_still() {
        let t0 = Instant::now();
        let mut driver = MotionDriver::new(0.0);
        assert_eq!(
            driver.value(on(), 2.0, 0.0, Curve::Out, t0),
            Tick { value: 2.0, wants_frame: false },
            "нулевая длительность — мгновенно"
        );
        assert_eq!(
            driver.value(on(), 3.0, f32::NAN, Curve::Out, t0),
            Tick { value: 3.0, wants_frame: false },
            "NaN длительность — мгновенно, не зависаем"
        );
        assert_eq!(driver.shown_at(t0), 3.0);
    }
}
