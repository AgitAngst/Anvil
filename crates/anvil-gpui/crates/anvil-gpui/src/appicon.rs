//! Значок программы для окна и exe: знак семьи (квадрат акцента со значком),
//! растеризованный без видеокарты.
//!
//! Перенос `crates/anvil-ui/src/appicon.rs` (`rgba`, `icon_data`, строки 14 и 31
//! исходника egui-набора) на фигуры GPUI-набора ([`crate::icons`]): формат
//! образа тот же — RGBA без предумножения, `size`×`size`×4 байта, тёмный свотч
//! акцента независимо от темы, значок утоплен на 19 % хром (`shrink(0.19)` в
//! исходнике), скругление квадрата 22 % стороны. Разница только в растеризаторе:
//! epaint раскладывал фигуры на треугольники, здесь те же фигуры
//! ([`IconShape`]) проверяются аналитически по 4×4 выборкам на пиксель и
//! складываются «поверх» в том же порядке — квадрат, затем значок. Толщина
//! линии значка — та же, что рисует [`crate::icons::paint`]
//! ([`crate::icons::stroke_width`]).

use gpui::Rgba;

use crate::icons::{Icon, IconShape, stroke_width};
use crate::palette::Accent;

/// Скругление квадрата знака, доля стороны (`s * 0.22` в `anvil-ui`).
const SQUARE_RADIUS_FRACTION: f32 = 0.22;
/// Утопление значка с каждой стороны, доля стороны (`s * 0.19` в `anvil-ui`).
const ICON_INSET_FRACTION: f32 = 0.19;
/// Выборок на сторону пикселя при растеризации (как `SS = 4` в исходнике).
const SS: usize = 4;

/// Значок `size`×`size`, RGBA без предумножения — как ждут `IconData` и ico.
pub fn rgba(accent: Accent, icon: Icon, size: u32) -> Vec<u8> {
    let swatch = accent.dark;
    let s = size as f32;
    let radius = s * SQUARE_RADIUS_FRACTION;
    let inset = s * ICON_INSET_FRACTION;
    let inner = s - 2.0 * inset;
    // Фигуры значка в пиксельных координатах квадрата [0, s)².
    let scale = inner / crate::sizes::ICON_GRID;
    let shapes = icon.geometry();
    let fill = to_bytes(swatch.fill);
    let on_fill = to_bytes(swatch.on_fill);
    let line = stroke_width(inner) / 2.0;

    let n = size as usize * SS;
    let step = 1.0 / SS as f32;
    let mut buf = vec![[0f32; 4]; n * n];
    for sy in 0..n {
        for sx in 0..n {
            let x = (sx as f32 + 0.5) * step;
            let y = (sy as f32 + 0.5) * step;
            let mut dst = [0f32; 4];
            // Квадрат акцента, затем фигуры значка поверх — тот же порядок,
            // что у шейпов в `appicon.rs` исходника.
            if in_rounded_rect(x, y, 0.0, 0.0, s, s, radius) {
                composite(&mut dst, &fill);
            }
            for shape in &shapes {
                if covers(shape, x, y, inset, scale, line) {
                    composite(&mut dst, &on_fill);
                }
            }
            buf[sy * n + sx] = dst;
        }
    }

    let size = size as usize;
    let mut out = vec![0u8; size * size * 4];
    if size == 0 {
        return out;
    }
    for y in 0..size {
        for x in 0..size {
            let mut sum = [0f32; 4];
            for sy in 0..SS {
                for sx in 0..SS {
                    let v = buf[(y * SS + sy) * n + x * SS + sx];
                    for k in 0..4 {
                        sum[k] += v[k];
                    }
                }
            }
            let count = (SS * SS) as f32;
            let alpha = sum[3] / count;
            let px = &mut out[(y * size + x) * 4..][..4];
            if alpha > 0.0 {
                for k in 0..3 {
                    px[k] = (sum[k] / count / alpha * 255.0).round().clamp(0.0, 255.0) as u8;
                }
                px[3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// Образ значка окна: те же поля, что `egui::IconData` в исходнике.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconData {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Значок окна для `ViewportBuilder::with_icon` (egui) — размер 64, как в исходнике.
/// В GPUI 0.3 у `WindowOptions` поля значка окна нет: потребитель отдаёт эти же
/// байты платформе (ico exe, значок панели задач) своим способом.
pub fn icon_data(accent: Accent, icon: Icon) -> IconData {
    const SIZE: u32 = 64;
    IconData { rgba: rgba(accent, icon, SIZE), width: SIZE, height: SIZE }
}

/// Канал цвета в байтах (палитра лежит на шаге 1/255, округление возвращает её как есть).
fn to_bytes(color: Rgba) -> [f32; 4] {
    let ch = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() / 255.0;
    [ch(color.r), ch(color.g), ch(color.b), ch(color.a)]
}

/// Предумноженный цвет `src` поверх `dst` (как сложение в исходном растеризаторе).
fn composite(dst: &mut [f32; 4], src: &[f32; 4]) {
    let rest = 1.0 - src[3];
    for k in 0..4 {
        dst[k] = src[k] + dst[k] * rest;
    }
}

/// Точка в скруглённом прямоугольнике `[min, max)` с радиусом `r` по всем углам.
fn in_rounded_rect(x: f32, y: f32, min_x: f32, min_y: f32, max_x: f32, max_y: f32, r: f32) -> bool {
    if x < min_x || x >= max_x || y < min_y || y >= max_y {
        return false;
    }
    let r = r.min((max_x - min_x) / 2.0).min((max_y - min_y) / 2.0);
    if r <= 0.0 {
        return true;
    }
    let cx = x.clamp(min_x + r, max_x - r);
    let cy = y.clamp(min_y + r, max_y - r);
    (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r
}

/// Расстояние от точки до сегмента: толщина обводок меряется им (круглый конец
/// и стык полилинии получаются сами, как у `Shape::path` с круглыми концами).
fn dist_to_segment(x: f32, y: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= 0.0 { 0.0 } else { (((x - a.0) * dx + (y - a.1) * dy) / len2).clamp(0.0, 1.0) };
    let px = a.0 + t * dx;
    let py = a.1 + t * dy;
    ((x - px) * (x - px) + (y - py) * (y - py)).sqrt()
}

/// Точка внутри многоугольника (правило чётности; граничные выборки на 4×4 сетке
/// дают только полупрозрачный край, как сглаживание треугольников в исходнике).
fn in_polygon(x: f32, y: f32, points: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Покрывает ли фигура значка точку: координаты сетки 24×24 сдвигаются на
/// `inset` и масштабируются `scale` px на единицу сетки.
fn covers(shape: &IconShape, x: f32, y: f32, inset: f32, scale: f32, half_line: f32) -> bool {
    let at = |p: (f32, f32)| (inset + p.0 * scale, inset + p.1 * scale);
    match shape {
        IconShape::Stroke { points, closed } => {
            if points.len() < 2 {
                return points.len() == 1 && {
                    let p = at(points[0]);
                    (x - p.0) * (x - p.0) + (y - p.1) * (y - p.1) <= half_line * half_line
                };
            }
            let mapped: Vec<(f32, f32)> = points.iter().map(|&p| at(p)).collect();
            let mut hit = false;
            for pair in mapped.windows(2) {
                hit |= dist_to_segment(x, y, pair[0], pair[1]) <= half_line;
            }
            if *closed {
                hit |= dist_to_segment(x, y, *mapped.last().expect(">= 2 точек"), mapped[0]) <= half_line;
            }
            hit
        }
        IconShape::Fill { points } => {
            let mapped: Vec<(f32, f32)> = points.iter().map(|&p| at(p)).collect();
            in_polygon(x, y, &mapped)
        }
        IconShape::Circle { cx, cy, r, filled } => {
            let (cx, cy) = at((*cx, *cy));
            let dist = ((x - cx) * (x - cx) + (y - cy) * (y - cy)).sqrt();
            if *filled { dist <= r * scale } else { (dist - r * scale).abs() <= half_line }
        }
        IconShape::RoundedRect { min, max, radius, filled } => {
            let (x1, y1) = at(*min);
            let (x2, y2) = at(*max);
            let r = radius * scale;
            if *filled {
                in_rounded_rect(x, y, x1, y1, x2, y2, r)
            } else {
                in_rounded_rect(x, y, x1, y1, x2, y2, r)
                    && !in_rounded_rect(
                        x,
                        y,
                        x1 + half_line,
                        y1 + half_line,
                        x2 - half_line,
                        y2 - half_line,
                        (r - half_line).max(0.0),
                    )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes_of(color: Rgba) -> [u8; 3] {
        let ch = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        [ch(color.r), ch(color.g), ch(color.b)]
    }

    /// Тот же тест, что в `anvil-ui`: угол прозрачен (скругление 22 %),
    /// середина левого края залита тёмным свотчем акцента.
    #[test]
    fn mark_is_opaque_inside_and_transparent_at_corner() {
        let size = 32;
        let px = rgba(Accent::VIOLET, Icon::Hammer, size);
        let at = |x: usize, y: usize| &px[(y * size as usize + x) * 4..][..4];
        assert_eq!(at(0, 0)[3], 0, "угол скруглён");
        assert_eq!(at(3, size as usize / 2)[3], 255, "край квадрата залит");
        let fill = bytes_of(Accent::VIOLET.dark.fill);
        assert_eq!(&at(3, size as usize / 2)[..3], &fill);
    }

    /// Формат образа: длина ровно `size*size*4`, ноль размера — пустой образ.
    #[test]
    fn rgba_format_is_size_squared_times_four() {
        assert_eq!(rgba(Accent::BLUE, Icon::Hive, 64).len(), 64 * 64 * 4);
        assert_eq!(rgba(Accent::BLUE, Icon::Hive, 16).len(), 16 * 16 * 4);
        assert!(rgba(Accent::BLUE, Icon::Hive, 0).is_empty());
    }

    /// Линии значка лежат цветом `on_fill` тёмного свотча: на размере 64 у
    /// значка есть полностью залитые пиксели этим цветом внутри квадрата.
    #[test]
    fn icon_lines_use_on_fill_of_the_dark_swatch() {
        let size = 64usize;
        let px = rgba(Accent::VIOLET, Icon::Hammer, size as u32);
        let on_fill = bytes_of(Accent::VIOLET.dark.on_fill);
        let mut found = false;
        for y in 0..size {
            for x in 0..size {
                let p = &px[(y * size + x) * 4..][..4];
                if p[3] == 255 && p[..3] == on_fill {
                    found = true;
                }
            }
        }
        assert!(found, "ни одного пикселя линий значка цветом on_fill");
    }

    /// `icon_data` — тот же образ, что `rgba(.., 64)`, с полями 64×64.
    #[test]
    fn icon_data_is_the_64px_image() {
        let data = icon_data(Accent::AMBER, Icon::Chat);
        assert_eq!((data.width, data.height), (64, 64));
        assert_eq!(data.rgba, rgba(Accent::AMBER, Icon::Chat, 64));
        assert_eq!(data.rgba.len(), 64 * 64 * 4);
    }
}
