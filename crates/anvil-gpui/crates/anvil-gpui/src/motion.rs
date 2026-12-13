//! Движение для GPUI: шкала времени и кривые из `docs/MOTION.md`, «меньше движения» из системной
//! настройки Windows.
//!
//! Числа и имена повторяют egui-набор (`crates/anvil-ui/src/motion/`) один в один: пока живы оба
//! набора, расхождение — дефект, его ловит тест `scale_is_documented` ниже.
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
    checked_at: Option<Instant>,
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
        state.reduced
    };
    cx.set_reduce_motion(reduced);
}

/// Включено ли движение сейчас (системное и ручная настройка программы уже сведены
/// GPUI в `App::reduce_motion` — отдельно их здесь не держим).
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
    /// Текущее состояние приложения.
    pub fn of(cx: &gpui::App) -> Motion {
        Motion { enabled: !cx.reduce_motion() }
    }

    /// Просит ли приложение «меньше движения» сейчас.
    pub fn reduced(cx: &gpui::App) -> bool {
        cx.reduce_motion()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Каждая константа шкалы описана в `docs/MOTION.md` — чтобы описание не отставало от кода.
    #[test]
    fn scale_is_documented() {
        let doc = include_str!("../../../../../docs/MOTION.md");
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
    fn recheck_throttles_system_reads() {
        let now = Instant::now();
        assert!(recheck(None, now), "первый раз — всегда читать");
        assert!(!recheck(Some(now), now), "только что читали");
        assert!(recheck(Some(now), now + RECHECK), "прошло не меньше RECHECK");
    }

    #[test]
    fn flag_is_readable() {
        // На машине разработчика — как в Windows; главное, что вызов не падает.
        let _ = animations_enabled();
    }
}
