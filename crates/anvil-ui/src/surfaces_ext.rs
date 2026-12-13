//! Спокойные поверхности, рамки, разделители и подписи статуса.
//!
//! Всё параметризовано цветом и размером вызывающего: модуль не знает ни
//! программы, ни её данных — только токены [`Palette`] и шкалу скруглений
//! набора. Геометрия — та же, что у помощников программ, собранных на этих
//! примитивах: кромка 1 px внутри, радиус карточки, слот разделителя строки.

use eframe::egui::{self, Color32, CornerRadius, FontId, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

use crate::theme::{Palette, radius, semibold};
use crate::widgets::{self, Tone};

/// Кромка спокойной поверхности: середина между `border` и `border_strong` —
/// спокойнее отдельной рамки карточки, но заметнее простого разделителя.
pub fn surface_border(p: &Palette) -> Color32 {
    p.border.lerp_to_gamma(p.border_strong, 0.5)
}

/// Поверхность: заливка `fill`, кромка 1 px тоном `stroke` внутри, скругление `corner`.
pub fn surface(ui: &Ui, rect: Rect, fill: Color32, stroke: Color32, corner: u8) {
    ui.painter().rect(rect, CornerRadius::same(corner), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
}

/// Групповая поверхность: заливка `card` с кромкой [`surface_border`], радиус карточки.
pub fn group_surface(ui: &Ui, p: &Palette, rect: Rect) {
    surface(ui, rect, p.card, surface_border(p), radius::CARD);
}

/// Кадр поверхности: заливка, кромка 1 px тоном `stroke`, скругление `corner`,
/// поля `margin_x` по бокам и `margin_y` сверху/снизу.
pub fn surface_frame(fill: Color32, stroke: Color32, corner: u8, margin_x: i8, margin_y: i8) -> egui::Frame {
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(corner)
        .inner_margin(Margin::symmetric(margin_x, margin_y))
}

/// Линия 1 px от `x0` до `x1` на высоте `y` тоном `color`.
pub fn hline(ui: &Ui, color: Color32, x0: f32, x1: f32, y: f32) {
    ui.painter().hline(x0..=x1, y, Stroke::new(1.0, color));
}

/// Разделитель внутри группы: линия тоном [`surface_border`] между `x0` и `x1`
/// (отступы от краёв задаёт вызывающий своими `x0`/`x1`).
pub fn inset_divider(ui: &Ui, p: &Palette, x0: f32, x1: f32, y: f32) {
    hline(ui, surface_border(p), x0, x1, y);
}

/// Разделитель строки внутри кадра: слот высотой `height` на всю доступную
/// ширину, линия тоном `color` от левого края плюс `indent` (не дальше правого)
/// до правого края — по центру слота.
pub fn row_divider(ui: &mut Ui, color: Color32, indent: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
    let x0 = (rect.left() + indent).min(rect.right());
    hline(ui, color, x0, rect.right(), rect.center().y);
}

/// Подпись группы: полужирная, размером `size`, тоном `color`, обычным регистром.
pub fn group_label(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    ui.label(RichText::new(text).font(semibold(size)).color(color));
}

/// Статус второй строкой: точка тона и слово 12.5 тоном тона (без пилюли).
/// При `separator` после слова — вертикальная черта шириной `separator_width`
/// и высотой 12 тоном `border_strong` с зазорами `separator_gap` по бокам;
/// без него — только зазор после слова той же величины.
pub fn status_second_line(
    ui: &mut Ui,
    p: &Palette,
    tone: Tone,
    shown: &str,
    separator: bool,
    separator_gap: f32,
    separator_width: f32,
) {
    let color = tone.color(p);
    widgets::dot(ui, tone);
    ui.add_space(4.0);
    let _ = ui.label(RichText::new(shown).font(FontId::proportional(12.5)).color(color));
    if separator {
        ui.add_space(separator_gap);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(separator_width, 12.0), Sense::hover());
        ui.painter().vline(rect.center().x, rect.y_range(), Stroke::new(1.0, p.border_strong));
        ui.add_space(separator_gap);
    } else {
        ui.add_space(separator_gap);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Accent, ThemeChoice};
    use eframe::egui::{self, Event, FullOutput, Pos2, RawInput, Shape};

    const SCREEN: Vec2 = Vec2::new(460.0, 300.0);

    /// Окно с темой набора: палитра в тестах передаётся функциям явно.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        crate::install(&ctx, Accent::BLUE, ThemeChoice::Light);
        ctx
    }

    fn palette(dark: bool) -> Palette {
        Palette::new(dark, Accent::BLUE)
    }

    /// Один кадр окна `SCREEN` с событиями `events`.
    fn run(ctx: &egui::Context, events: Vec<Event>, mut add: impl FnMut(&mut Ui)) -> FullOutput {
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| add(ui));
        output.textures_delta.clear();
        output
    }

    /// Заливка, кромка, скругление и вид кромки прямоугольника на экране.
    fn rect_shape(output: &FullOutput, rect: Rect) -> (Color32, Stroke, CornerRadius, StrokeKind) {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Rect(shape) if shape.rect == rect => {
                    Some((shape.fill, shape.stroke, shape.corner_radius, shape.stroke_kind))
                }
                _ => None,
            })
            .expect("поверхность не нарисована")
    }

    /// Отрезок цвета `color` на экране.
    fn line_of(output: &FullOutput, color: Color32) -> [Pos2; 2] {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::LineSegment { points, stroke } if stroke.color == color => Some(*points),
                _ => None,
            })
            .expect("линия не нарисована")
    }

    fn texts(output: &FullOutput) -> Vec<(String, Pos2, Vec2)> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some((text.galley.text().to_string(), text.pos, text.galley.size())),
                _ => None,
            })
            .collect()
    }

    /// Групповая поверхность — карточка: заливка `card`, спокойная кромка 1 px внутри, радиус карточки.
    #[test]
    fn the_group_surface_keeps_the_card_tokens() {
        let ctx = context();
        for dark in [false, true] {
            let p = palette(dark);
            let rect = Rect::from_min_size(Pos2::new(12.0, 12.0), Vec2::new(300.0, 120.0));
            let output = run(&ctx, vec![], |ui| group_surface(ui, &p, rect));
            let (fill, stroke, corner, kind) = rect_shape(&output, rect);
            assert_eq!(fill, p.card, "заливка группы");
            assert_eq!(corner, CornerRadius::same(radius::CARD), "радиус группы");
            assert_eq!(kind, StrokeKind::Inside, "кромка группы не внутри");
            assert!((stroke.width - 1.0).abs() < 0.01, "кромка {} вместо 1 px", stroke.width);
            assert_eq!(stroke.color, surface_border(&p), "тон кромки группы");
        }
    }

    /// Спокойная кромка — между `border` и `border_strong` в обеих темах, но не равна ни одному краю.
    #[test]
    fn the_calm_border_sits_between_the_two_borders() {
        for dark in [false, true] {
            let p = palette(dark);
            let calm = surface_border(&p);
            assert_ne!(calm, p.border);
            assert_ne!(calm, p.border_strong);
            let channels =
                [(calm.r(), p.border.r(), p.border_strong.r()), (calm.g(), p.border.g(), p.border_strong.g())];
            for (value, edge, strong) in channels {
                assert!(value > edge.min(strong) && value < edge.max(strong), "канал {value} вне {edge}…{strong}");
            }
        }
    }

    /// Внутренний разделитель — 1 px спокойной кромки ровно от `x0` до `x1` на высоте `y`.
    #[test]
    fn the_inset_divider_draws_the_calm_line_between_its_ends() {
        let ctx = context();
        let p = palette(false);
        let output = run(&ctx, vec![], |ui| inset_divider(ui, &p, 40.0, 260.0, 33.0));
        let points = line_of(&output, surface_border(&p));
        assert_eq!(points[0], Pos2::new(40.0, 33.0));
        assert_eq!(points[1], Pos2::new(260.0, 33.0));
    }

    /// Разделитель строки — слот 9 px: линия по центру слота от отступа до правого края.
    #[test]
    fn a_row_divider_holds_the_nine_pixel_slot() {
        let ctx = context();
        let p = palette(false);
        let mut slot = Rect::NOTHING;
        let output = run(&ctx, vec![], |ui| {
            row_divider(ui, surface_border(&p), 12.0, 9.0);
            slot = ui.min_rect();
        });
        assert!((slot.height() - 9.0).abs() < 0.01, "слот {} вместо 9 px", slot.height());
        let points = line_of(&output, surface_border(&p));
        assert!((points[0].x - (slot.left() + 12.0)).abs() < 0.01, "линия не от отступа: {points:?}");
        assert!((points[1].x - slot.right()).abs() < 0.01, "линия не до правого края: {points:?}");
        assert!((points[0].y - slot.center().y).abs() < 0.01, "линия не по центру слота");
    }

    /// Кадр поверхности: поля вызывающего по бокам и сверху/снизу, кромка и заливка — его же;
    /// рамка с полями 14×6 отличается от рамки 4×2 ровно на удвоенную разницу.
    #[test]
    fn the_surface_frame_keeps_the_margins_it_is_given() {
        let ctx = context();
        let p = palette(false);
        let mut rects = [Rect::NOTHING; 2];
        let mut inner = [Vec2::ZERO; 2];
        let output = run(&ctx, vec![], |ui| {
            for (index, (margin_x, margin_y)) in [(14_i8, 6_i8), (4, 2)].into_iter().enumerate() {
                let framed = surface_frame(p.card, surface_border(&p), radius::CARD, margin_x, margin_y)
                    .show(ui, |ui| ui.label("Поля диалога"));
                rects[index] = framed.response.rect;
                inner[index] = framed.inner.rect.size();
            }
        });
        let side = (rects[0].width() - inner[0].x) / 2.0;
        let side_narrow = (rects[1].width() - inner[1].x) / 2.0;
        let top = (rects[0].height() - inner[0].y) / 2.0;
        let top_narrow = (rects[1].height() - inner[1].y) / 2.0;
        assert!((side - side_narrow - 10.0).abs() < 0.01, "боковые поля {side} и {side_narrow}");
        assert!((top - top_narrow - 4.0).abs() < 0.01, "верхние поля {top} и {top_narrow}");
        let (fill, stroke, corner, _) = rect_shape(&output, rects[0]);
        assert_eq!(fill, p.card);
        assert_eq!(stroke.color, surface_border(&p));
        assert_eq!(corner, CornerRadius::same(radius::CARD));
    }

    /// Подпись группы: полужирным заданного размера, тоном вызывающего.
    #[test]
    fn the_group_label_keeps_the_semibold_and_the_tone() {
        let ctx = context();
        let p = palette(true);
        let output = run(&ctx, vec![], |ui| group_label(ui, "Поведение", 13.0, p.weak));
        assert!(texts(&output).iter().any(|(text, _, _)| text == "Поведение"), "подпись не нарисована");
        let format = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.text() == "Поведение" => {
                    Some(shape.galley.job.sections[0].format.clone())
                }
                _ => None,
            })
            .expect("подпись без раскладки");
        assert_eq!(format.font_id, semibold(13.0));
        assert_eq!(format.color, p.weak);
    }

    /// Статус второй строки: цвет тона у точки и слова, при разделителе — черта 12 px `border_strong`
    /// через зазор 6 после слова; без разделителя черты нет.
    #[test]
    fn the_status_line_draws_the_separator_only_when_asked() {
        let ctx = context();
        let p = palette(false);
        let color = Tone::Success.color(&p);
        let output = run(&ctx, vec![], |ui| {
            ui.horizontal(|ui| status_second_line(ui, &p, Tone::Success, "Свободно", true, 6.0, 2.0));
        });
        let (word_pos, word_size) = texts(&output)
            .iter()
            .find(|(text, _, _)| text == "Свободно")
            .map(|(_, pos, size)| (*pos, *size))
            .expect("слово статуса не нарисовано");
        let job_color = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.text() == "Свободно" => {
                    Some(shape.galley.job.sections[0].format.color)
                }
                _ => None,
            })
            .expect("слово без раскладки");
        assert_eq!(job_color, color, "слово статуса не тоном");
        assert!(
            output.shapes.iter().any(|clipped| matches!(&clipped.shape, Shape::Circle(circle) if circle.fill == color)),
            "точка статуса не тоном"
        );
        let points = line_of(&output, p.border_strong);
        let length = (points[1].y - points[0].y).abs();
        assert!((length - 12.0).abs() < 0.01, "черта {length} вместо 12 px");
        assert!(points[0].x > word_pos.x + word_size.x, "черта налезла на слово");
        // Зазор — параметр вызывающего: его увеличение на 10 сдвигает черту ровно на 10.
        let separator_x = |gap: f32| {
            let output = run(&ctx, vec![], |ui| {
                ui.horizontal(|ui| status_second_line(ui, &p, Tone::Success, "Свободно", true, gap, 2.0));
            });
            line_of(&output, p.border_strong)[0].x
        };
        let near = separator_x(6.0);
        let far = separator_x(16.0);
        assert!((far - near - 10.0).abs() < 0.01, "зазор не следует параметру: {near} и {far}");
        let output = run(&ctx, vec![], |ui| {
            ui.horizontal(|ui| status_second_line(ui, &p, Tone::Success, "Свободно", false, 6.0, 2.0));
        });
        assert!(
            !output.shapes.iter().any(
                |clipped| matches!(&clipped.shape, Shape::LineSegment { stroke, .. } if stroke.color == p.border_strong)
            ),
            "без разделителя нарисована черта"
        );
    }
}
