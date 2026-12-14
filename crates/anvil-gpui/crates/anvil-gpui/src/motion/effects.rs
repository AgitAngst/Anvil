//! Эффекты: чистая математика (`fn(t) -> число`) и рисование в `canvas` GPUI поверх `Window`.
//!
//! Здесь нет состояния и нет времени — фазу `t` (0..1) даёт [`super::Motion`]: `once` для
//! одноразового, `cycle` для бесконечного. Так эффект одинаково рисуется в кадре и в тесте, а
//! «меньше движения» решает вызывающий: `cycle` при выключенном движении отдаёт 0 — эффект стоит.
//!
//! Перенос из egui-набора (`crates/anvil-ui/src/motion/effects.rs`): формулы, числа и кривые —
//! те же; рисование — `Window::paint_path` вместо `egui::Painter` (в GPUI рисовать можно только
//! в paint-колбэке `canvas`). Поэтому каждая рисующая функция первым аргументом берёт
//! `&mut Window`, цвета — `gpui::Rgba` из [`crate::palette::Palette`], а штрих egui
//! (`Stroke { width, color }`) распадается на пару (`width: f32`, `color: Rgba`).
//!
//! Новый эффект: функция сюда, строка в `docs/MOTION.md`, пример в витрине. Своих цветов здесь нет.

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

use gpui::{Bounds, Hsla, Path, PathBuilder, Pixels, Point, Rgba, Window, point, px};

use super::{GATHER, ease_out, ease_standard};

/// См. [`super::stagger`] — в egui-наборе эта функция жила здесь; в GPUI-наборе она уже в
/// `motion` (шкала и кривые одним файлом), имя сохранено реэкспортом ради паритета.
pub use super::stagger;

// ─── Математика ─────────────────────────────────────────────────────────────

/// Линейная интерполяция (аналог `egui::lerp` по диапазону).
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Цвет с прозрачностью, умноженной на `factor` (аналог `gamma_multiply` в egui).
fn alpha(color: Rgba, factor: f32) -> Rgba {
    Rgba { a: (color.a * factor).clamp(0.0, 1.0), ..color }
}

/// Мигание «идёт»: прозрачность 1 → 0.35 → 1 за цикл (`phase` 0..1). Фаза 0 — ровно 1.
pub fn blink(phase: f32) -> f32 {
    let half = if phase < 0.5 { phase * 2.0 } else { (1.0 - phase) * 2.0 };
    lerp(1.0, 0.35, ease_standard(half))
}

/// Встряска: затухающее колебание по x в px; `t` 0..1, три размаха.
pub fn shake_offset(t: f32, amplitude: f32) -> f32 {
    if t >= 1.0 { 0.0 } else { amplitude * (1.0 - t) * (t * 3.0 * TAU).sin() }
}

/// Вспышка: сила 1 → 0.
pub fn flash(t: f32) -> f32 {
    1.0 - ease_out(t)
}

/// Появление: `(прозрачность, сдвиг вниз в px)`; в конце `(1, 0)`.
pub fn enter(t: f32) -> (f32, f32) {
    let e = ease_out(t);
    (e, (1.0 - e) * 6.0)
}

// ─── Пути ───────────────────────────────────────────────────────────────────

/// Точки дуги окружности от угла `from` до `to` (радианы, 0 — вправо, по часовой): 32 отрезка.
pub fn arc(center: Point<Pixels>, radius: f32, from: f32, to: f32) -> Vec<Point<Pixels>> {
    let steps = 32;
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            point(center.x + px(a.cos() * radius), center.y + px(a.sin() * radius))
        })
        .collect()
}

/// Путь-круг для заливки точки/кольца: 48 отрезков по дуге `0..TAU`.
fn circle_path(center: Point<Pixels>, radius: f32) -> Option<Path> {
    let mut builder = PathBuilder::fill();
    let points = arc(center, radius, 0.0, TAU);
    builder.move_to(points[0]);
    for p in &points[1..] {
        builder.line_to(*p);
    }
    builder.close();
    builder.build().ok()
}

/// Путь линии по точкам заданной толщины.
fn stroke_path(points: &[Point<Pixels>], width: f32) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut builder = PathBuilder::stroke(px(width));
    builder.move_to(*first);
    for p in rest {
        builder.line_to(*p);
    }
    builder.build().ok()
}

/// Путь кольца: сплошной — замкнутая дуга, пунктирный — та же дуга с `dash_array` 4/4
/// (числа те же, что `Shape::dashed_line(…, 4.0, 4.0)` в egui-наборе).
fn ring_path(center: Point<Pixels>, radius: f32, width: f32, dashed: bool) -> Option<Path> {
    if radius <= 0.0 || width <= 0.0 {
        return None;
    }
    let mut points = arc(center, radius, 0.0, TAU);
    points.push(points[0]);
    if dashed {
        let mut builder = PathBuilder::stroke(px(width)).dash_array(&[px(4.0), px(4.0)]);
        builder.move_to(points[0]);
        for p in &points[1..] {
            builder.line_to(*p);
        }
        builder.build().ok()
    } else {
        stroke_path(&points, width)
    }
}

/// Нарисовать линию по точкам; пустой или вырожденный путь молча не рисуется.
fn paint_line(window: &mut Window, points: &[Point<Pixels>], width: f32, color: Rgba) {
    if width <= 0.0 {
        return;
    }
    if let Some(path) = stroke_path(points, width) {
        window.paint_path(path, Hsla::from(color));
    }
}

/// Залитый круг — точка кадра (живая точка, концы линий, точки «печатает» из виджетов).
pub fn filled_circle(window: &mut Window, center: Point<Pixels>, radius: f32, color: Rgba) {
    paint_circle(window, center, radius, color);
}

/// Нарисовать залитый круг; радиус ≤ 0 — ничего.
fn paint_circle(window: &mut Window, center: Point<Pixels>, radius: f32, color: Rgba) {
    if radius <= 0.0 {
        return;
    }
    if let Some(path) = circle_path(center, radius) {
        window.paint_path(path, Hsla::from(color));
    }
}

// ─── Рисование ──────────────────────────────────────────────────────────────

/// Кольцо; `dashed` — пунктиром («нет ответа», «переподключение»).
pub fn ring(window: &mut Window, center: Point<Pixels>, radius: f32, width: f32, color: Rgba, dashed: bool) {
    if let Some(path) = ring_path(center, radius, width, dashed) {
        window.paint_path(path, Hsla::from(color));
    }
}

/// Дуга ожидания: четверть окружности, бегущая по кругу. `phase` 0..1 — от `Motion::cycle(SPIN)`;
/// `tail` — бледный «хвост» ещё на четверть впереди (так у подключения).
pub fn spin_arc(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    width: f32,
    color: Rgba,
    phase: f32,
    tail: bool,
) {
    let start = -FRAC_PI_2 - FRAC_PI_4 + phase * TAU;
    paint_line(window, &arc(center, radius, start, start + FRAC_PI_2), width, color);
    if tail {
        paint_line(window, &arc(center, radius, start + FRAC_PI_2, start + FRAC_PI_2 * 2.0), width, alpha(color, 0.35));
    }
}

/// Дымка ожидания: кольца `radii` по очереди стягиваются к кругу. `cycle` 0..1 — от
/// `Motion::cycle(GATHER)`.
pub fn gather_rings(window: &mut Window, center: Point<Pixels>, radii: &[f32], color: Rgba, cycle: f32) {
    for (i, base) in radii.iter().enumerate() {
        let phase = (cycle - 0.2 / GATHER * i as f32).rem_euclid(1.0);
        let e = ease_standard(phase);
        let scale = lerp(1.12, 0.84, e);
        let a = if phase < 0.35 { phase / 0.35 * 0.6 } else { (1.0 - phase) / 0.65 * 0.6 };
        ring(window, center, base * scale, 1.0, alpha(color, a), false);
    }
}

/// Что сгущается и расходится в [`settle`].
pub struct Settle<'a> {
    /// Радиус кольца, в которое дымка сгущается.
    pub core: f32,
    /// Внешние кольца дымки: радиус и прозрачность; они гаснут, пока идёт сгущение.
    pub rings: &'a [(f32, f32)],
    pub haze: Rgba,
    pub wave: Rgba,
}

/// «Подключено» — единственный яркий момент окна: дымка сгущается в сплошное кольцо на месте
/// дуги (`t` 0..1 за `EMPHASIS`) и расходится одной волной (`w` 0..1 за `WAVE` с `WAVE_DELAY`).
pub fn settle(window: &mut Window, center: Point<Pixels>, s: &Settle, t: f32, w: f32) {
    let e = ease_out(t);
    let a = if t < 0.55 { t / 0.55 } else { 1.0 };
    ring(window, center, s.core * lerp(1.36, 1.0, e), lerp(1.0, 3.0, e), alpha(s.haze, a), false);
    let fade = 1.0 - e;
    if fade > 0.0 {
        for (radius, ra) in s.rings {
            ring(window, center, radius * lerp(1.0, 0.82, e), 1.0, alpha(s.haze, ra * fade), false);
        }
    }
    // И одна волна — один всплеск, потом тишина.
    if w > 0.0 && w < 1.0 {
        let e = ease_out(w);
        ring(window, center, s.core * lerp(1.0, 1.42, e), 2.0, alpha(s.wave, 0.55 * (1.0 - e)), false);
    }
}

/// Ломаная `points`, нарисованная на долю `t` своей длины.
fn partial_path(points: &[Point<Pixels>], t: f32) -> Vec<Point<Pixels>> {
    if points.len() < 2 {
        return points.to_vec();
    }
    let dist = |a: Point<Pixels>, b: Point<Pixels>| {
        ((b.x.as_f32() - a.x.as_f32()).powi(2) + (b.y.as_f32() - a.y.as_f32()).powi(2)).sqrt()
    };
    let total: f32 = points.windows(2).map(|w| dist(w[0], w[1])).sum();
    let mut left = total * t.clamp(0.0, 1.0);
    let mut shown = vec![points[0]];
    if left <= 0.0 {
        return shown;
    }
    for pair in points.windows(2) {
        let len = dist(pair[0], pair[1]);
        if left >= len {
            shown.push(pair[1]);
            left -= len;
        } else {
            let f = if len > 0.0 { left / len } else { 0.0 };
            shown.push(point(
                pair[0].x + px((pair[1].x.as_f32() - pair[0].x.as_f32()) * f),
                pair[0].y + px((pair[1].y.as_f32() - pair[0].y.as_f32()) * f),
            ));
            break;
        }
    }
    shown
}

/// Ломаная на долю `t` с круглым концом (кружок в конце дорисовывания — как в egui-наборе).
fn draw_path(window: &mut Window, points: &[Point<Pixels>], t: f32, width: f32, color: Rgba) {
    let shown = partial_path(points, t);
    if shown.len() < 2 {
        return;
    }
    paint_line(window, &shown, width, color);
    if let Some(end) = shown.last() {
        paint_circle(window, *end, width / 2.0, color);
    }
}

/// Галочка, дорисовываемая от начала к концу: `t` 0..1 — доля пути (уже пропущенная через кривую).
pub fn check_mark(window: &mut Window, bounds: Bounds<Pixels>, t: f32, width: f32, color: Rgba) {
    let at = |x: f32, y: f32| {
        point(
            bounds.origin.x + px(bounds.size.width.as_f32() * x),
            bounds.origin.y + px(bounds.size.height.as_f32() * y),
        )
    };
    draw_path(window, &[at(0.22, 0.52), at(0.42, 0.72), at(0.78, 0.30)], t, width, color);
}

/// Крестик: сначала одна черта, потом другая.
pub fn cross_mark(window: &mut Window, bounds: Bounds<Pixels>, t: f32, width: f32, color: Rgba) {
    let at = |x: f32, y: f32| {
        point(
            bounds.origin.x + px(bounds.size.width.as_f32() * x),
            bounds.origin.y + px(bounds.size.height.as_f32() * y),
        )
    };
    draw_path(window, &[at(0.30, 0.30), at(0.70, 0.70)], (t * 2.0).min(1.0), width, color);
    if t > 0.5 {
        draw_path(window, &[at(0.70, 0.30), at(0.30, 0.70)], (t * 2.0 - 1.0).min(1.0), width, color);
    }
}

/// «Пинг» живой точки: одно кольцо расходится и гаснет, дальше пауза. `phase` 0..1 — от
/// `Motion::cycle(PING)`.
pub fn ping(window: &mut Window, center: Point<Pixels>, from: f32, to: f32, color: Rgba, phase: f32) {
    const ACTIVE: f32 = 0.7;
    if phase >= ACTIVE {
        return;
    }
    let e = ease_out(phase / ACTIVE);
    ring(window, center, lerp(from, to, e), 1.5, alpha(color, 0.55 * (1.0 - e)), false);
}

/// Три точки «печатает»: по очереди подпрыгивают и светлеют. `phase` 0..1 — от `Motion::cycle(DOTS)`.
pub fn typing_dots(window: &mut Window, center: Point<Pixels>, gap: f32, radius: f32, color: Rgba, phase: f32) {
    for i in 0..3 {
        let local = (phase - i as f32 * 0.16).rem_euclid(1.0);
        let bump = if local < 0.5 { (local / 0.5 * PI).sin() } else { 0.0 };
        let pos = point(center.x + px((i as f32 - 1.0) * gap), center.y - px(bump * radius * 1.4));
        paint_circle(window, pos, radius, alpha(color, 0.35 + 0.65 * bump));
    }
}

/// Полосы блика скелетона по фазе: `(левая, правая, сила 0..1)` в px от левого края `bounds`,
/// уже обрезанные по плашке. Геометрия та же, что у меша в egui-наборе: полоса шириной
/// `max(0.4 * ширина, 40)`, сила — треугольник 0 → 1 → 0 от левого края полосы к правому.
/// В GPUI per-vertex градиента у пути нет, поэтому полоса рисуется 16 полосками этой силы.
fn shimmer_strips(bounds: Bounds<Pixels>, phase: f32) -> Vec<(f32, f32, f32)> {
    const STRIPS: usize = 16;
    let width = bounds.size.width.as_f32();
    let left = bounds.origin.x.as_f32();
    let band = (width * 0.4).max(40.0);
    let x = lerp(left - band, left + width, phase.clamp(0.0, 1.0));
    (0..STRIPS)
        .filter_map(|i| {
            let a = x + band * i as f32 / STRIPS as f32;
            let b = x + band * (i + 1) as f32 / STRIPS as f32;
            let lo = a.max(left);
            let hi = b.min(left + width);
            if hi <= lo {
                return None;
            }
            let mid = (lo + hi) / 2.0;
            let u = ((mid - x) / band).clamp(0.0, 1.0);
            let force = (1.0 - (2.0 * u - 1.0).abs()).clamp(0.0, 1.0);
            Some((lo, hi, force))
        })
        .collect()
}

/// Точки скруглённого прямоугольника (дуги углов — по 6 отрезков, как в `icons` набора).
fn rounded_rect_points(bounds: Bounds<Pixels>, radius: f32) -> Vec<Point<Pixels>> {
    let x1 = bounds.origin.x.as_f32();
    let y1 = bounds.origin.y.as_f32();
    let x2 = x1 + bounds.size.width.as_f32();
    let y2 = y1 + bounds.size.height.as_f32();
    let half = ((x2 - x1).min(y2 - y1) / 2.0).max(0.0);
    let r = radius.min(half);
    let at = |x: f32, y: f32| point(px(x), px(y));
    if r <= 0.0 {
        return vec![at(x1, y1), at(x2, y1), at(x2, y2), at(x1, y2)];
    }
    let mut points = Vec::new();
    let seg = |out: &mut Vec<Point<Pixels>>, cx: f32, cy: f32, from: f32, to: f32, skip_first: bool| {
        for p in arc(at(cx, cy), r, from, to).iter().skip(usize::from(skip_first)) {
            out.push(*p);
        }
    };
    seg(&mut points, x2 - r, y1 + r, -FRAC_PI_2, 0.0, false);
    seg(&mut points, x2 - r, y2 - r, 0.0, FRAC_PI_2, true);
    seg(&mut points, x1 + r, y2 - r, FRAC_PI_2, PI, true);
    seg(&mut points, x1 + r, y1 + r, PI, 1.5 * PI, true);
    points
}

/// Насколько полоска блика у вертикального края `bounds` срезана скруглением сверху (и снизу —
/// симметрично): у самого края — радиус угла, в `corner` px от края — 0 (дуга окружности угла,
/// центр окружности в `corner` px от обоих краёв). Чистое ядро клиппинга блика по плашке.
fn corner_inset(x: f32, bounds: Bounds<Pixels>, corner: f32) -> f32 {
    let width = bounds.size.width.as_f32();
    let r = corner.min((width.min(bounds.size.height.as_f32())) / 2.0).max(0.0);
    if r <= 0.0 {
        return 0.0;
    }
    let dx = (x - bounds.origin.x.as_f32()).min(bounds.origin.x.as_f32() + width - x);
    if dx >= r { 0.0 } else { r - (r * r - (r - dx).powi(2)).max(0.0).sqrt() }
}

/// Скелетон: плашка `base` и бегущий по ней блик `glow`. `phase` 0..1 — от `Motion::cycle(SHIMMER)`;
/// `None` — блика нет (движение выключено): просто плашка. `corner` — радиус скругления в px
/// (`radius::SMALL` в egui-наборе был `u8`).
pub fn shimmer(window: &mut Window, bounds: Bounds<Pixels>, corner: f32, base: Rgba, glow: Rgba, phase: Option<f32>) {
    // Плашка одним залитым скруглённым путём.
    let mut builder = PathBuilder::fill();
    let points = rounded_rect_points(bounds, corner);
    if let Some((first, rest)) = points.split_first() {
        builder.move_to(*first);
        for p in rest {
            builder.line_to(*p);
        }
        builder.close();
        if let Ok(path) = builder.build() {
            window.paint_path(path, Hsla::from(base));
        }
    }
    let Some(phase) = phase else { return };
    let top = bounds.origin.y;
    let bottom = bounds.origin.y + bounds.size.height;
    for (a, b, force) in shimmer_strips(bounds, phase) {
        // Полоска срезана по скруглению углов плашки (дуга между a и b аппроксимируется
        // прямой между точками окружности углов — при радиусе 4px это субпиксель).
        let ia = px(corner_inset(a, bounds, corner));
        let ib = px(corner_inset(b, bounds, corner));
        let mut strip = PathBuilder::fill();
        strip.move_to(point(px(a), top + ia));
        strip.line_to(point(px(b), top + ib));
        strip.line_to(point(px(b), bottom - ib));
        strip.line_to(point(px(a), bottom - ia));
        strip.close();
        if let Ok(path) = strip.build() {
            window.paint_path(path, Hsla::from(alpha(glow, force)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn bounds() -> Bounds<Pixels> {
        Bounds::new(point(px(10.0), px(10.0)), size(px(24.0), px(24.0)))
    }

    #[test]
    fn blink_is_flat_at_phase_zero_and_dips_in_the_middle() {
        assert_eq!(blink(0.0), 1.0);
        assert!((blink(0.5) - 0.35).abs() < 1e-4);
        assert!((blink(1.0) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn shake_starts_at_rest_swings_and_dies_out() {
        assert_eq!(shake_offset(0.0, 6.0), 0.0);
        let swing = (1..40).map(|i| shake_offset(i as f32 / 40.0, 6.0).abs()).fold(0.0f32, f32::max);
        assert!(swing > 3.0 && swing <= 6.0, "размах {swing}");
        assert_eq!(shake_offset(1.0, 6.0), 0.0);
    }

    #[test]
    fn flash_and_enter_end_at_rest() {
        assert_eq!(flash(0.0), 1.0);
        assert_eq!(flash(1.0), 0.0);
        assert_eq!(enter(0.0), (0.0, 6.0));
        assert_eq!(enter(1.0), (1.0, 0.0));
    }

    #[test]
    fn stagger_grows_then_caps() {
        assert_eq!(stagger(0), 0.0);
        assert!(stagger(3) > stagger(1));
        assert_eq!(stagger(super::super::STAGGER_MAX), stagger(super::super::STAGGER_MAX + 50));
    }

    #[test]
    fn arc_points_lie_on_the_circle() {
        let center = point(px(10.0), px(10.0));
        let points = arc(center, 5.0, 0.0, TAU);
        assert_eq!(points.len(), 33, "32 отрезка, концы включены");
        for p in &points {
            let r = ((p.x.as_f32() - 10.0).powi(2) + (p.y.as_f32() - 10.0).powi(2)).sqrt();
            assert!((r - 5.0).abs() < 1e-3, "точка не на круге: {p:?}");
        }
        // Фаза 0 дуги ожидания — как в наборе: старт на -3π/4 от оси x.
        let angle = -FRAC_PI_2 - FRAC_PI_4;
        let start = arc(center, 5.0, angle, angle + FRAC_PI_2)[0];
        assert!((start.x.as_f32() - (10.0 + 5.0 * angle.cos())).abs() < 1e-3, "{start:?}");
        assert!((start.y.as_f32() - (10.0 + 5.0 * angle.sin())).abs() < 1e-3, "{start:?}");
    }

    #[test]
    fn partial_path_grows_along_the_polyline() {
        let pts = vec![point(px(0.0), px(0.0)), point(px(10.0), px(0.0)), point(px(10.0), px(10.0))];
        assert_eq!(partial_path(&pts, 0.0), vec![pts[0]], "t=0 — только старт (draw_path молчит)");
        let half = partial_path(&pts, 0.5);
        assert_eq!(half.len(), 3);
        assert_eq!(half[2], point(px(10.0), px(0.0)), "половина длины — конец первого отрезка");
        assert_eq!(partial_path(&pts, 1.0), pts, "t=1 — весь путь");
        assert_eq!(partial_path(&pts, 2.0), pts, "t>1 зажат");
    }

    #[test]
    fn shimmer_strips_stay_inside_and_peak_in_the_middle() {
        let b = Bounds::new(point(px(0.0), px(0.0)), size(px(200.0), px(12.0)));
        // Фаза 0.5: полоса посередине плашки.
        let strips = shimmer_strips(b, 0.5);
        assert!(!strips.is_empty());
        for (a, c, force) in &strips {
            assert!(*a >= 0.0 && *c <= 200.0, "полоса {a}..{c} вне плашки");
            assert!((0.0..=1.0).contains(force), "сила {force}");
        }
        let peak = strips.iter().map(|s| s.2).fold(0.0f32, f32::max);
        assert!(peak > 0.9, "середина полосы — полная сила: {peak}");
        // Края плашки силой не светятся: крайние полосы слабее пика.
        assert!(strips.first().unwrap().2 < peak && strips.last().unwrap().2 < peak);
        // Фаза 1 — полоса целиком за правым краем: ни одной полосы на плашке.
        assert!(shimmer_strips(b, 1.0).is_empty(), "блик ушёл — плашка чиста");
    }

    #[test]
    fn ring_paths_build_and_degenerate_ones_do_not() {
        let c = point(px(0.0), px(0.0));
        assert!(ring_path(c, 5.0, 1.5, false).is_some(), "сплошное кольцо");
        assert!(ring_path(c, 5.0, 1.5, true).is_some(), "пунктирное кольцо (dash_array 4/4)");
        assert!(ring_path(c, 0.0, 1.5, false).is_none(), "радиус 0 — нечего рисовать");
        assert!(circle_path(c, 2.5).is_some() && circle_path(c, 0.0).is_some(), "круг заливки строится");
    }

    #[test]
    fn shimmer_strips_are_clipped_by_the_corner_arc() {
        let b = Bounds::new(point(px(0.0), px(0.0)), size(px(100.0), px(20.0)));
        // У самого края полоска срезана на весь радиус, в corner px от края — уже нет.
        assert!((corner_inset(0.0, b, 4.0) - 4.0).abs() < 1e-4, "возле края");
        assert_eq!(corner_inset(4.0, b, 4.0), 0.0, "дальше радиуса — прямо");
        assert_eq!(corner_inset(50.0, b, 4.0), 0.0, "середина — прямо");
        assert!((corner_inset(100.0, b, 4.0) - 4.0).abs() < 1e-4, "правый край симметричен");
        assert_eq!(corner_inset(0.0, b, 0.0), 0.0, "без скругления среза нет");
        // Точка среза лежит на окружности угла (центр в (4,4) для левого верхнего).
        let x = 1.0;
        let y = corner_inset(x, b, 4.0);
        let d2 = (x - 4.0).powi(2) + (y - 4.0).powi(2);
        assert!((d2 - 16.0).abs() < 1e-3, "точка на дуге угла: {d2}");
    }

    #[test]
    fn rounded_rect_points_close_the_shape() {
        let pts = rounded_rect_points(bounds(), 4.0);
        assert!(pts.len() > 8, "углы — дуги: {}", pts.len());
        for p in &pts {
            assert!(
                p.x.as_f32() >= 10.0 && p.x.as_f32() <= 34.0 && p.y.as_f32() >= 10.0 && p.y.as_f32() <= 34.0,
                "точка {p:?} вне плашки"
            );
        }
        assert_eq!(rounded_rect_points(bounds(), 0.0).len(), 4, "без скругления — прямоугольник");
    }
}
