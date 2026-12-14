//! Ход работы: полоса прогресса и крутилка для GPUI 0.3.0.
//!
//! Числа и цвета — те же, что у `progress`/`spinner` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md` / `docs/MOTION.md`:
//! дорожка 6 px ([`sizes::PROGRESS_TRACK_H`]) цвета `raised`, заливка и отрезок —
//! `accent`, дуга крутилки — `accent_text` на кольце `raised`, толщина линии 2.
//! Доля наступает плавно за ступень `GRAPH` (300 мс, приход); неизвестная доля —
//! бегущий отрезок шириной 30 % дорожки; крутилка — дуга 252° (1.4π) одним оборотом
//! за `SPIN` (1000 мс, линейно).
//!
//! Кадры и покой. В покое кадры не просятся, и это держит сам GPUI, а не надежда на
//! вызывающего:
//!
//! - известная доля едет пружиной ([`SpringAnimation`]): пока она не улеглась —
//!   кадр за кадром, легла — ни одного; при уменьшенном движении пружина сразу
//!   встаёт на цель и кадров не просит;
//! - отрезок и дуга висят на повторяющейся анимации (`repeat_synced`): GPUI при
//!   уменьшенном движении даёт повторяющейся анимации начальную фазу и кадров не
//!   просит, а отрезок в этом случае рисуется неподвижным посередине дорожки
//!   (как в наборе), дуга — неподвижной на начальной фазе.
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1 и [`crate::a11y`]:
//! имя для диктора — обязательный аргумент конструктора (локализованное, от
//! вызывающего: например `tr(lang, "Загрузка")` или собранное `format!`),
//! конструктор сам ставит роль `ProgressIndicator`, имя и значение. Узел выходит
//! в дерево доступности, но остановкой Tab не является и фокус не берёт: это не
//! управляющий элемент, а состояние процесса. У известной доли значение —
//! [`aria_percent`]: минимум 0, максимум 100, значение — доля в процентах; у
//! неизвестной и у крутилки числового значения нет — диктор называет это
//! неопределённым ходом. Палитра — обязательный аргумент конструктора, как у
//! [`crate::kbd::Kbd`]: без неё индикатор на этапе компиляции не собирается,
//! запасной темы нет; тему каждый кадр передаёт вызывающий (§3.3).
//!
//! Подключение:
//!
//! ```text
//! // отрисовка (язык и тема — из состояния вида программы):
//! Progress::new(palette, "upload", tr(lang, "Загрузка"), Some(done as f32 / total as f32))
//!     .width(220.0)
//! Progress::indeterminate(palette, "build", tr(lang, "Сборка"))
//! Spinner::new(palette, "job", tr(lang, "Работа")) // размер по умолчанию 14
//! ```
//!
//! В списке ходов одной строкой — составной путь, как у кнопок набора:
//! стабильный [`ElementId`] (`named_usize` по индексу или из строки-ключа) и
//! владеющее локализованное имя (`String`/`SharedString` из `format!`):
//!
//! ```text
//! Progress::at(palette, ElementId::named_usize("job-progress", i), format!("Задача {}", name), Some(f))
//!     .width(160.0)
//! ```

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnimationExt, App, DefiniteLength, ElementId, PathBuilder, Rgba, Role, SharedString, SpringAnimation, SpringConfig,
    Window, canvas, div, point, px,
};

use crate::a11y::Semantics;
use crate::motion::{self, Curve};
use crate::palette::Palette;
use crate::sizes;

/// Отрезок неизвестной доли: доля ширины дорожки, как в `anvil-ui` (0.3).
const SEGMENT_FRACTION: f32 = 0.3;
/// Период пробега отрезка, с: в наборе `t = (time * 0.8).fract()`, то есть 1/0.8 с.
const SEGMENT_PERIOD_SECS: f32 = 1.25;
/// Крутилка по умолчанию, px: так её зовут почти все экраны Anvil (14; реже 16 и 18).
const DEFAULT_SPINNER_SIZE: f32 = 14.0;
/// Толщина линии крутилки, px (как `Stroke::new(2.0, …)` в наборе).
const SPINNER_STROKE: f32 = 2.0;
/// Дуга крутилки, радианы: 1.4π (252°) — столько же, сколько чертит набор.
const SPINNER_SWEEP: f32 = std::f32::consts::PI * 1.4;
/// Число отрезков полилинии дуги (как `(0..=24)` в наборе).
const SPINNER_POINTS: usize = 25;

/// Пружина доли: критическое демпфирование с собственной частотой 30/с
/// (жёсткость 900, масса 1, демпфирование 60). Один шаг за ступень `GRAPH`
/// проходит 99.9 % пути, а четверть ступени (75 мс) — больше 0.6, как приход
/// `ease_out`: по ощущению это те же 300 мс, но пружина умеет менять цель на
/// лету от текущего отображаемого значения (сохраняет положение и скорость),
/// чего одноразовая анимация GPUI не умеет. Тесты ниже держат эти числа.
const FRACTION_SPRING: SpringConfig = SpringConfig::new(900.0, 60.0, 1.0);

/// Личность индикатора: статическая пара ([`Semantics`]) или списочная —
/// составной стабильный [`ElementId`] и владеющее имя. Оба пути дальше идут
/// одной семантикой, как у кнопок набора.
enum Identity {
    /// Одиночный индикатор экрана: статические `id` и имя.
    Static(Semantics),
    /// Строка списка: `id` по префиксу и индексу или ключу, имя — владеющее.
    Owned { id: ElementId, name: SharedString },
}

/// Долю приводим к диапазону 0..1: NaN — в 0 (пустой ход), бесконечности и выход
/// за края — к краям. Доля из программы (`done/total` при нуле) не должна ронять
/// или растягивать дорожку.
fn clamp_fraction(fraction: f32) -> f32 {
    if fraction.is_nan() { 0.0 } else { fraction.clamp(0.0, 1.0) }
}

/// Значение для дерева доступности, проценты: `Some(42.0)` у известной доли 0.42,
/// `None` — хода нет данных (неизвестная доля, крутилка).
fn aria_percent(fraction: Option<f32>) -> Option<f64> {
    // Десятая процента: 0.42 как `f32` — это 41.999998…, а диктору и дереву такое
    // значение ни к чему; округление до 0.1% точность хода не теряет заметно.
    fraction.map(|f| (f64::from(clamp_fraction(f)) * 1000.0).round() / 10.0)
}

/// Геометрия бегущего отрезка по фазе цикла 0..1: `(левая граница, ширина)` в
/// долях ширины дорожки. Отрезок идёт от «целиком слева за краем» до «целиком
/// справа за краем» и на краях обрезан дорожкой — ровно как отрезок в наборе
/// (`lerp((left - w)..=right, t)` с обрезкой по дорожке).
fn segment_geometry(phase: f32) -> (f32, f32) {
    let phase = if phase.is_nan() { 0.0 } else { phase.clamp(0.0, 1.0) };
    (-SEGMENT_FRACTION + (1.0 + SEGMENT_FRACTION) * phase, SEGMENT_FRACTION)
}

/// Неподвижный отрезок при уменьшенном движении: посередине дорожки.
fn static_segment_geometry() -> (f32, f32) {
    ((1.0 - SEGMENT_FRACTION) / 2.0, SEGMENT_FRACTION)
}

/// Точки дуги крутилки: центр и радиус — в px, фаза 0..1 — доля оборота за `SPIN`.
/// Дуга тянется на [`SPINNER_SWEEP`] от начальной точки фазы.
fn arc_points(center_x: f32, center_y: f32, radius: f32, phase: f32) -> Vec<gpui::Point<gpui::Pixels>> {
    let phase = if phase.is_nan() { 0.0 } else { phase.clamp(0.0, 1.0) };
    let start = phase * std::f32::consts::TAU;
    (0..SPINNER_POINTS)
        .map(|i| {
            let angle = start + i as f32 / (SPINNER_POINTS - 1) as f32 * SPINNER_SWEEP;
            point(px(center_x + angle.cos() * radius), px(center_y + angle.sin() * radius))
        })
        .collect()
}

/// Цвет GPUI из канала палитры (как `col` в примере окна).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Полоса прогресса: известная доля ([`Progress::determinate`]) наступает плавно,
/// неизвестная ([`Progress::indeterminate`]) — бегущим отрезком. Высота дорожки —
/// [`sizes::PROGRESS_TRACK_H`] (6), ширина — вся доступная, если не задана
/// характерная `.width(px)` (в egui-наборе ширина — обязательный аргумент).
#[derive(IntoElement)]
pub struct Progress {
    identity: Identity,
    fraction: Option<f32>,
    palette: Palette,
    width: Option<f32>,
}

impl Progress {
    /// Полоса с долей `fraction`: `Some(0.42)` — известно, `None` — неизвестно
    /// сколько (как первый аргумент `progress` в egui-наборе). Палитра, `id` и
    /// имя для диктора — обязательны на этапе компиляции, как у `Kbd`.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, fraction: Option<f32>) -> Progress {
        Progress::from_identity(Identity::Static(Semantics::interactive(id, name)), fraction, palette)
    }

    /// Списочная полоса: составной стабильный `id` и владеющее имя — см. документацию модуля.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, fraction: Option<f32>) -> Progress {
        Progress::from_identity(Identity::Owned { id, name: name.into() }, fraction, palette)
    }

    /// Известная доля одним именем: вызов без `Some` не даст спутать с неизвестной.
    pub fn determinate(palette: Palette, id: &'static str, name: &'static str, fraction: f32) -> Progress {
        Progress::new(palette, id, name, Some(fraction))
    }

    /// Неизвестная доля: бегущий отрезок; при уменьшенном движении стоит посередине.
    pub fn indeterminate(palette: Palette, id: &'static str, name: &'static str) -> Progress {
        Progress::new(palette, id, name, None)
    }

    /// Списочная полоса с известной долей.
    pub fn determinate_at(palette: Palette, id: ElementId, name: impl Into<SharedString>, fraction: f32) -> Progress {
        Progress::at(palette, id, name, Some(fraction))
    }

    /// Списочная полоса с неизвестной долей.
    pub fn indeterminate_at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Progress {
        Progress::at(palette, id, name, None)
    }

    fn from_identity(identity: Identity, fraction: Option<f32>, palette: Palette) -> Progress {
        Progress { identity, fraction, palette, width: None }
    }

    /// Узел индикатора: статический `id` как есть, списочный — составной.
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

    /// Доля в диапазоне 0..1, если известна; `None` — неизвестно.
    fn value(&self) -> Option<f32> {
        self.fraction.map(clamp_fraction)
    }

    /// Точная ширина дорожки, px (как аргумент `width` у `progress` в egui-наборе).
    /// Без неё дорожка тянется на всю доступную ширину родителя.
    pub fn width(mut self, width: f32) -> Progress {
        self.width = Some(width.max(0.0));
        self
    }
}

impl RenderOnce for Progress {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Палитра пришла конструктором — обязательна на этапе компиляции.
        let palette = self.palette;
        let id = self.element_id();
        let name = self.accessible_name();
        debug_assert!(!name.is_empty(), "полоса прогресса без имени для диктора");

        // Семантика — на корне с id: анимация внутри не должна её нести (обёртка
        // анимации GPUI роль вложенного элемента не пробрасывает), поэтому
        // анимируется только заливка внутри дорожки.
        let mut track = div()
            .id(id.clone())
            .role(Role::ProgressIndicator)
            .aria_label(name)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .relative()
            .h(px(sizes::PROGRESS_TRACK_H))
            .rounded(px(sizes::PROGRESS_TRACK_H / 2.0))
            .overflow_hidden()
            .bg(col(palette.raised));
        track = match self.width {
            Some(width) => track.w(px(width)),
            None => track.w_full(),
        };
        if let Some(percent) = aria_percent(self.value()) {
            track = track.aria_numeric_value(percent);
        }

        let radius = px(sizes::PROGRESS_TRACK_H / 2.0);
        match self.value() {
            Some(fraction) => {
                // Доля едет пружиной от текущего отображаемого значения: цель на
                // лету, положение и скорость сохраняются; легла — кадров нет.
                let fill = div()
                    .h_full()
                    .w(DefiniteLength::Fraction(fraction))
                    .rounded(radius)
                    .bg(col(palette.accent))
                    .with_spring(
                        ElementId::from(format!("{id}-fill")),
                        SpringAnimation::new(FRACTION_SPRING).to(fraction).from(fraction),
                        move |this, value| this.w(DefiniteLength::Fraction(clamp_fraction(value))),
                    );
                track.child(fill)
            }
            None => {
                // Бегущий отрезок: при уменьшенном движении GPUI фазу не крутит и
                // кадров не просит; отрезок тогда неподвижен посередине.
                let reduced = cx.reduce_motion();
                let fill =
                    div().absolute().top(px(0.0)).h_full().rounded(radius).bg(col(palette.accent)).with_animation(
                        ElementId::from(format!("{id}-segment")),
                        motion::repeat_synced_animation(SEGMENT_PERIOD_SECS, Curve::Linear),
                        move |this, phase| {
                            let (left, width) =
                                if reduced { static_segment_geometry() } else { segment_geometry(phase) };
                            this.left(DefiniteLength::Fraction(left)).w(DefiniteLength::Fraction(width))
                        },
                    );
                track.child(fill)
            }
        }
    }
}

/// Крутилка: дуга на круге — «идёт работа» там, где полоса не помещается.
/// Рисуется `canvas`-путём по квадрату стороны `size` (по умолчанию
/// [`DEFAULT_SPINNER_SIZE`], 14): кольцо `raised`, дуга 252° `accent_text`,
/// линия 2 px — как `spinner` в egui-наборе, но оборот дуги — ступень `SPIN`.
#[derive(IntoElement)]
pub struct Spinner {
    identity: Identity,
    palette: Palette,
    size: f32,
}

impl Spinner {
    /// Крутилка: палитра, `id` узла и имя для диктора — обязательны на этапе компиляции.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> Spinner {
        Spinner::from_identity(Identity::Static(Semantics::interactive(id, name)), palette)
    }

    /// Списочная крутилка: составной стабильный `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Spinner {
        Spinner::from_identity(Identity::Owned { id, name: name.into() }, palette)
    }

    fn from_identity(identity: Identity, palette: Palette) -> Spinner {
        Spinner { identity, palette, size: DEFAULT_SPINNER_SIZE }
    }

    /// Узел индикатора: статический `id` как есть, списочный — составной.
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

    /// Сторона квадрата крутилки, px (как аргумент `size` у `spinner` в egui-наборе).
    pub fn size(mut self, size: f32) -> Spinner {
        self.size = size.max(0.0);
        self
    }
}

impl RenderOnce for Spinner {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        // Палитра пришла конструктором — обязательна на этапе компиляции.
        let palette = self.palette;
        let id = self.element_id();
        let name = self.accessible_name();
        debug_assert!(!name.is_empty(), "крутилка без имени для диктора");
        let size = self.size;

        // Фаза живёт в общей ячейке: её ставит аниматор обёртки, а `canvas` читает
        // в момент рисования. При уменьшенном движении GPUI повторяющейся
        // анимации даёт начальную фазу и кадров не просит — дуга просто стоит.
        let phase = Rc::new(Cell::new(0.0_f32));
        let paint_phase = Rc::clone(&phase);
        let track = palette.raised;
        let arc = palette.accent_text;
        let drawing = canvas(
            move |_bounds, _window, _cx| (),
            move |bounds, _state, window, _cx| {
                // Радиус — как в наборе: половина стороны минус 1.5 (половина
                // линии 2 плюс запас 0.5), чтобы линия не вылезла за квадрат.
                let radius = (size / 2.0 - 1.5).max(0.0);
                let center = bounds.center();
                let (cx, cy) = (center.x.as_f32(), center.y.as_f32());
                if radius > 0.0 {
                    // Кольцо-подложка: полный круг двумя полудугами.
                    let mut ring = PathBuilder::stroke(px(SPINNER_STROKE));
                    ring.move_to(point(px(cx + radius), px(cy)));
                    ring.arc_to(point(px(radius), px(radius)), px(0.0), false, true, point(px(cx - radius), px(cy)));
                    ring.arc_to(point(px(radius), px(radius)), px(0.0), false, true, point(px(cx + radius), px(cy)));
                    if let Ok(path) = ring.build() {
                        window.paint_path(path, col(track));
                    }
                    // Бегущая дуга по точкам фазы.
                    let mut stroke = PathBuilder::stroke(px(SPINNER_STROKE));
                    let points = arc_points(cx, cy, radius, paint_phase.get());
                    if let Some((first, rest)) = points.split_first() {
                        stroke.move_to(*first);
                        for p in rest {
                            stroke.line_to(*p);
                        }
                    }
                    if let Ok(path) = stroke.build() {
                        window.paint_path(path, col(arc));
                    }
                }
            },
        )
        .w(px(size))
        .h(px(size));

        let animated = div().w(px(size)).h(px(size)).child(drawing).with_animation(
            ElementId::from(format!("{id}-spin")),
            motion::repeat_synced_animation(motion::SPIN, Curve::Linear),
            move |this, delta| {
                phase.set(delta);
                this
            },
        );

        div().id(id).role(Role::ProgressIndicator).aria_label(name).w(px(size)).h(px(size)).child(animated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;
    use gpui::SpringState;
    use std::time::Duration;

    #[test]
    fn fraction_is_clamped_and_nan_is_empty() {
        assert_eq!(clamp_fraction(0.42), 0.42);
        assert_eq!(clamp_fraction(-0.5), 0.0);
        assert_eq!(clamp_fraction(1.5), 1.0);
        assert_eq!(clamp_fraction(f32::NAN), 0.0, "NaN не должен растягивать дорожку");
        assert_eq!(clamp_fraction(f32::INFINITY), 1.0);
        assert_eq!(clamp_fraction(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn accessible_value_is_percent_or_absent() {
        let pct = aria_percent(Some(0.42)).unwrap();
        assert!((pct - 42.0).abs() < 1e-4, "0.42 в процентах: {pct}");
        assert_eq!(aria_percent(Some(0.0)), Some(0.0));
        assert_eq!(aria_percent(Some(1.0)), Some(100.0));
        assert_eq!(aria_percent(Some(2.0)), Some(100.0), "значение не выходит за максимум");
        assert_eq!(aria_percent(Some(f32::NAN)), Some(0.0));
        assert_eq!(aria_percent(None), None, "неизвестная доля — без числового значения");
    }

    #[test]
    fn segment_travels_and_clips_at_the_edges() {
        let (left, width) = segment_geometry(0.0);
        assert!((left + width).abs() < 1e-6, "в начале отрезок целиком слева за краем: {left}");
        let (left_mid, _) = segment_geometry(0.5);
        assert!(left_mid > 0.0, "в середине отрезок уже на дорожке");
        let (left_end, _) = segment_geometry(1.0);
        assert!((left_end - 1.0).abs() < 1e-6, "в конце отрезок целиком справа за краем: {left_end}");
        assert_eq!(segment_geometry(0.25).1, SEGMENT_FRACTION);
        // Фаза вне цикла не выводит отрезок дальше краёв.
        assert_eq!(segment_geometry(-1.0), segment_geometry(0.0));
        assert_eq!(segment_geometry(2.0), segment_geometry(1.0));
        assert_eq!(segment_geometry(f32::NAN), segment_geometry(0.0));
    }

    #[test]
    fn reduced_motion_segment_stands_in_the_middle() {
        let (left, width) = static_segment_geometry();
        assert_eq!(width, SEGMENT_FRACTION);
        assert_eq!(left, (1.0 - SEGMENT_FRACTION) / 2.0);
        assert!((left + width / 2.0 - 0.5).abs() < 1e-6, "центр отрезка — центр дорожки");
    }

    #[test]
    fn fraction_spring_settles_like_graph_without_overshoot() {
        // Критическое демпфирование: без перелёта за цель (доля не бывает больше 1).
        let (_, damping_ratio) = FRACTION_SPRING.canonical();
        assert!((damping_ratio - 1.0).abs() < 1e-3, "доля демпфирования {damping_ratio}");
        let mut state = SpringState { position: 0.0, velocity: 0.0 };
        for _ in 0..120 {
            state = FRACTION_SPRING.step(state, 1.0, 1.0 / 60.0);
            assert!(state.position >= 0.0 && state.position <= 1.0 + 1e-6, "перелёт: {}", state.position);
        }
        assert!((state.position - 1.0).abs() < 1e-3, "за 2 с пружина легла: {}", state.position);

        // За ступень GRAPH (300 мс) путь пройден почти весь, за четверть — как приход.
        let quarter = FRACTION_SPRING.step(SpringState::default(), 1.0, motion::GRAPH / 4.0);
        assert!(quarter.position > 0.6, "четверть GRAPH: {}", quarter.position);
        let full = FRACTION_SPRING.step(SpringState::default(), 1.0, motion::GRAPH);
        assert!(full.position > 0.99, "весь GRAPH: {}", full.position);

        // Время успокоения — рядом с GRAPH: не скачок и не ползёт дальше кадра.
        let settle = FRACTION_SPRING.settle_time(SpringState::default(), 1.0, 0.001);
        assert!(
            settle >= Duration::from_millis(200) && settle <= Duration::from_millis(450),
            "успокоение {settle:?} против GRAPH {} мс",
            (motion::GRAPH * 1000.0) as u64
        );
    }

    #[test]
    fn fraction_spring_retargets_from_current_position() {
        // Цель сменилась по пути: пружина идёт от текущего значения, без скачка назад.
        let mut state = FRACTION_SPRING.step(SpringState::default(), 0.8, 0.1);
        let before = state.position;
        state = FRACTION_SPRING.step(state, 0.2, 1.0 / 60.0);
        assert!(state.position < before, "новая цель тянет назад от текущего: {before} -> {}", state.position);
        assert!(state.position >= 0.0, "не провалилась под ноль");
    }

    #[test]
    fn spinner_arc_is_a_fixed_sweep_on_a_circle() {
        let points = arc_points(7.0, 7.0, 5.5, 0.0);
        assert_eq!(points.len(), SPINNER_POINTS);
        // Фаза 0: дуга начинается справа от центра и тянется на 1.4π.
        assert!(
            (points[0].x.as_f32() - 12.5).abs() < 1e-4 && points[0].y.as_f32() == 7.0,
            "старт дуги: {:?}",
            points[0]
        );
        let last = points[SPINNER_POINTS - 1];
        let expect_x = 7.0 + SPINNER_SWEEP.cos() * 5.5;
        let expect_y = 7.0 + SPINNER_SWEEP.sin() * 5.5;
        assert!(
            (last.x.as_f32() - expect_x).abs() < 1e-4 && (last.y.as_f32() - expect_y).abs() < 1e-4,
            "конец дуги: {last:?}"
        );
        for p in &points {
            let r = ((p.x.as_f32() - 7.0).powi(2) + (p.y.as_f32() - 7.0).powi(2)).sqrt();
            assert!((r - 5.5).abs() < 1e-4, "точка не на круге: {p:?}");
        }
        // Фаза сдвигает дугу по кругу, размер её не меняет.
        let shifted = arc_points(7.0, 7.0, 5.5, 0.25);
        assert!(
            (shifted[0].x.as_f32() - 7.0).abs() < 1e-4 && (shifted[0].y.as_f32() - 12.5).abs() < 1e-4,
            "старт фазы 0.25: {:?}",
            shifted[0]
        );
    }

    #[test]
    fn colors_come_from_the_palette_in_both_themes() {
        for dark in [true, false] {
            for accent in Accent::ALL {
                let p = Palette::new(dark, accent);
                assert_ne!(p.raised, p.accent, "{}/{}: дорожка и заливка совпали бы", accent.name, dark);
                assert_ne!(p.raised, p.accent_text, "{}/{}: кольцо и дуга совпали бы", accent.name, dark);
            }
        }
        // Дорожка и кольцо — raised, заливка — accent, дуга — accent_text (как в anvil-ui);
        // высоты держит sizes.
        assert_eq!(sizes::PROGRESS_TRACK_H, 6.0);
        assert_eq!(DEFAULT_SPINNER_SIZE, 14.0);
    }

    #[test]
    fn constructors_keep_id_name_and_fraction() {
        // Палитра — обязательный аргумент конструктора: без неё не собирается.
        let light = Palette::new(false, Accent::BLUE);
        let progress = Progress::determinate(light, "upload", "Загрузка", 0.42);
        assert_eq!(progress.element_id(), ElementId::from("upload"));
        assert_eq!(&*progress.accessible_name(), "Загрузка");
        assert_eq!(progress.value(), Some(0.42));
        assert!(!progress.palette.dark, "светлая палитра осталась светлой, запасной тёмной нет");

        let unknown = Progress::indeterminate(light, "build", "Сборка");
        assert_eq!(unknown.value(), None, "неизвестная доля без значения");

        let clamped = Progress::new(light, "c", "Скачать", Some(7.0));
        assert_eq!(clamped.value(), Some(1.0), "доля ограничена единицей");

        let spinner = Spinner::new(light, "job", "Работа");
        assert_eq!(spinner.element_id(), ElementId::from("job"));
        assert_eq!(&*spinner.accessible_name(), "Работа");
        assert_eq!(spinner.size, DEFAULT_SPINNER_SIZE);
        assert_eq!(Spinner::new(light, "j", "Работа").size(18.0).size, 18.0);
    }

    #[test]
    fn list_rows_get_stable_distinct_ids_and_owned_names() {
        let p = Palette::new(true, Accent::BLUE);
        let first = Progress::at(p, ElementId::named_usize("job-progress", 0), "Задача 1", Some(0.5));
        let second =
            Progress::determinate_at(p, ElementId::named_usize("job-progress", 1), format!("Задача {}", 2), 0.25);
        assert_ne!(first.element_id(), second.element_id());
        assert_eq!(&*second.accessible_name(), "Задача 2");

        // Владеющее имя без утечки: исходная строка умирает до проверок.
        let spinner = {
            let dynamic = format!("Работа {}", "проекта-7");
            Spinner::at(p, ElementId::from(format!("job-{}", 7)), dynamic)
        };
        assert_eq!(&*spinner.accessible_name(), "Работа проекта-7");
        assert_eq!(spinner.element_id(), ElementId::from("job-7".to_owned()));
    }
}
