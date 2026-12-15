//! Спокойные поверхности, рамки, разделители и подпись статуса: аналоги
//! `surface_frame`, `surface_border`, `group_surface`, `inset_divider`,
//! `row_divider` и `status_second_line` в `anvil-ui`
//! (`crates/anvil-ui/src/surfaces_ext.rs`, ветка `kit/integration`).
//!
//! Числа и цвета — те же, что в egui-наборе: кромка спокойной поверхности
//! 1 px тоном [`surface_border`] (середина между `border` и `border_strong`
//! в гамме, как `lerp_to_gamma` там), радиус карточки
//! ([`sizes::RADIUS_CARD`]), разделитель строки — слот высотой по умолчанию
//! 9 px с линией 1 px по центру, вторая строка статуса — точка тоном,
//! подпись 12.5 тоном, вертикальный разделитель 12 px `border_strong` с
//! зазором по бокам. Всё параметризовано вызывающим (заливка, кромка,
//! радиус, поля, отступ, зазор) — модуль не знает ни программы, ни её данных,
//! только палитру и шкалу.
//!
//! В GPUI нет прямоугольного канваса под произвольные координаты, поэтому
//! egui-сигнатуры с `Rect`/`x0..x1`/`y` здесь — элементы-декорации с теми же
//! числами: [`SurfaceFrame`] и [`GroupSurface`] — рамки с полями, [`InsetDivider`]
//! и [`RowDivider`] — линии во всю ширину с отступами вызывающего,
//! [`StatusSecondLine`] — строка точки и подписи. Это не интерактивные узлы:
//! в дерево доступности их не ставят (роли нет вовсе), смысл несёт уже
//! названный родитель (строка списка, карточка), как декоративные точка и
//! бейдж в [`crate::text`]. Исключение — текст статуса: он просто текст
//! внутри названной строки; отдельное имя ему не заводят, чтобы диктор не
//! читал статус дважды.
//!
//! Палитра — обязательный аргумент конструкторов поверхностей от палитры:
//! без неё компонент не собирается, тёмной подстановки нет, как у остальных
//! компонентов набора. Движения нет: поверхности статичны и кадров не просят.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod surfaces;
//! pub use surfaces::{GroupSurface, InsetDivider, RowDivider, StatusSecondLine, SurfaceFrame, surface_border};
//!
//! // группа строк в карточке с рамкой спокойной поверхности:
//! GroupSurface::new(palette).padding_x(16.0).padding_y(6.0).child(row1).child(RowDivider::new(palette).indent(12.0)).child(row2)
//! // рамка с произвольными заливкой и полями (как egui surface_frame):
//! SurfaceFrame::new(palette.card, surface_border(&palette), sizes::RADIUS_CARD, 14.0, 6.0).child(content)
//! // вторая строка статуса внутри названной строки списка:
//! StatusSecondLine::new(palette, Tone::Success, tr(lang, "Свободно")).separator(false)
//! ```

use gpui::prelude::*;
use gpui::{App, Rgba, SharedString, Window, div};

use crate::palette::Palette;
use crate::sizes;
use crate::text::Dot;
use crate::types::Tone;
use crate::typography::Role as TextRole;

/// Толщина кромки спокойной поверхности и линий разделителей, px.
pub const SURFACE_BORDER_W: f32 = 1.0;
/// Высота слота разделителя строки по умолчанию, px (как `row_divider(…, 9.0)`
/// у вызывающих egui-набора).
pub const ROW_DIVIDER_H: f32 = 9.0;
/// Высота вертикальной черты второй строки статуса, px.
pub const STATUS_SEPARATOR_H: f32 = 12.0;
/// Зазор после слова статуса до черты (и после неё), px по умолчанию.
pub const STATUS_SEPARATOR_GAP: f32 = 6.0;
/// Ширина вертикальной черты статуса, px по умолчанию.
pub const STATUS_SEPARATOR_W: f32 = 2.0;
/// Зазор между точкой статуса и словом, px (как `add_space(4.0)` в egui).
pub const STATUS_DOT_GAP: f32 = 4.0;
/// Размер подписи второй строки статуса, px (как `FontId::proportional(12.5)`).
pub const STATUS_TEXT_SIZE: f32 = 12.5;

/// Канал цвета в линейном свете (гамма-декодирование sRGB, как
/// `lerp_to_gamma` в egui): спокойная кромка — середина в линейном свете,
/// а не по байтам.
fn linear(channel: f32) -> f32 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Линейный канал обратно в sRGB (кодирование).
fn srgb(channel: f32) -> f32 {
    let c = channel.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// Кромка спокойной поверхности: середина между `border` и `border_strong`
/// в гамме (`border.lerp_to_gamma(border_strong, 0.5)` в egui-наборе) —
/// спокойная отдельная рамка карточки, но заметнее простого разделителя.
pub fn surface_border(palette: &Palette) -> Rgba {
    let mix = |a: f32, b: f32| srgb(linear(a) + (linear(b) - linear(a)) * 0.5);
    Rgba {
        r: mix(palette.border.r, palette.border_strong.r),
        g: mix(palette.border.g, palette.border_strong.g),
        b: mix(palette.border.b, palette.border_strong.b),
        a: 1.0,
    }
}

/// Цвет GPUI из канала палитры (как `col` в остальных компонентах набора).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Цвет тона по палитре (как `Tone::color` в egui-наборе и помощники в
/// `rows`/`text`): нейтральный — `weak`, акцентный — `accent_text`, дальше
/// статусные токены. Дублирует помощники других модулей: те приватные.
fn tone_color(palette: &Palette, tone: Tone) -> Rgba {
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

/// Кадр поверхности: заливка `fill`, кромка 1 px тоном `stroke` внутри,
/// скругление `corner`, поля `margin_x` по бокам и `margin_y` сверху/снизу —
/// прямой аналог `surface_frame` egui-набора. Цвета — токены переданной
/// палитры вызывающего, своих цветов модуль не знает.
#[derive(gpui::IntoElement)]
pub struct SurfaceFrame {
    fill: Rgba,
    stroke: Rgba,
    corner: f32,
    margin_x: f32,
    margin_y: f32,
    children: Vec<gpui::AnyElement>,
}

impl SurfaceFrame {
    /// Кадр: заливка, кромка, радиус и поля — все числа вызывающего.
    pub fn new(fill: Rgba, stroke: Rgba, corner: f32, margin_x: f32, margin_y: f32) -> SurfaceFrame {
        SurfaceFrame {
            fill,
            stroke,
            corner,
            margin_x: margin_x.max(0.0),
            margin_y: margin_y.max(0.0),
            children: Vec::new(),
        }
    }

    /// Групповая поверхность в кадре: заливка `card`, спокойная кромка и
    /// радиус карточки (как `group_surface` там) с полями вызывающего.
    pub fn group(palette: Palette, margin_x: f32, margin_y: f32) -> SurfaceFrame {
        SurfaceFrame::new(palette.card, surface_border(&palette), sizes::RADIUS_CARD, margin_x, margin_y)
    }

    /// Содержимое кадра (строки, текст). Кадр сам колонка: дети идут сверху вниз.
    pub fn child(mut self, element: impl IntoElement) -> SurfaceFrame {
        self.children.push(element.into_any_element());
        self
    }
}

impl RenderOnce for SurfaceFrame {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .px(sizes::px(self.margin_x))
            .py(sizes::px(self.margin_y))
            .rounded(sizes::px(self.corner))
            .border_1()
            .border_color(col(self.stroke))
            .bg(col(self.fill))
            .children(self.children)
    }
}

/// Групповая поверхность: заливка `card` с кромкой [`surface_border`] и
/// радиусом карточки — `group_surface` egui-набора. Поля по умолчанию нулевые
/// (строки группы сами несут свои отступы); `.padding_x`/`.padding_y` ставят
/// поля кадра. Сама — колонка детей сверху вниз.
#[derive(gpui::IntoElement)]
pub struct GroupSurface {
    frame: SurfaceFrame,
}

impl GroupSurface {
    /// Группа на палитре: заливка `card`, спокойная кромка, радиус карточки.
    pub fn new(palette: Palette) -> GroupSurface {
        GroupSurface { frame: SurfaceFrame::group(palette, 0.0, 0.0) }
    }

    /// Боковые поля содержимого, px.
    pub fn padding_x(mut self, margin_x: f32) -> GroupSurface {
        self.frame.margin_x = margin_x.max(0.0);
        self
    }

    /// Поля сверху и снизу, px.
    pub fn padding_y(mut self, margin_y: f32) -> GroupSurface {
        self.frame.margin_y = margin_y.max(0.0);
        self
    }

    /// Содержимое группы (строки вызывающего).
    pub fn child(mut self, element: impl IntoElement) -> GroupSurface {
        self.frame.children.push(element.into_any_element());
        self
    }
}

impl RenderOnce for GroupSurface {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.frame
    }
}

/// Разделитель внутри группы: линия 1 px тоном [`surface_border`] на всю
/// доступную ширину минус боковые поля вызывающего (`inset_divider` там:
/// концы линии задаёт вызывающий своими `x0`/`x1`). Декорация: узла в дереве
/// нет, ячейку занимает ровно 1 px.
#[derive(gpui::IntoElement)]
pub struct InsetDivider {
    color: Rgba,
    margin_x: f32,
}

impl InsetDivider {
    /// Разделитель спокойной поверхности на палитре, во всю ширину.
    pub fn new(palette: Palette) -> InsetDivider {
        InsetDivider { color: surface_border(&palette), margin_x: 0.0 }
    }

    /// Тон линии — токен переданной палитры (по умолчанию спокойная кромка).
    pub fn color(mut self, color: Rgba) -> InsetDivider {
        self.color = color;
        self
    }

    /// Отступ линии от обоих краёв, px (её концы у вызывающего).
    pub fn margin_x(mut self, margin_x: f32) -> InsetDivider {
        self.margin_x = margin_x.max(0.0);
        self
    }
}

impl RenderOnce for InsetDivider {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div().w_full().h(sizes::px(SURFACE_BORDER_W)).mx(sizes::px(self.margin_x)).flex_none().bg(col(self.color))
    }
}

/// Разделитель строки внутри кадра: слот высотой [`ROW_DIVIDER_H`] (ставится
/// `.height(..)`) на всю доступную ширину, линия 1 px по центру слота от
/// левого края плюс `indent` (не дальше правого) до правого края —
// `row_divider` egui-набора. Декорация: в дерево не попадает.
#[derive(gpui::IntoElement)]
pub struct RowDivider {
    color: Rgba,
    indent: f32,
    height: f32,
}

impl RowDivider {
    /// Разделитель спокойной поверхности: слот 9 px, отступ линии 0.
    pub fn new(palette: Palette) -> RowDivider {
        RowDivider { color: surface_border(&palette), indent: 0.0, height: ROW_DIVIDER_H }
    }

    /// Тон линии — токен переданной палитры (по умолчанию спокойная кромка).
    pub fn color(mut self, color: Rgba) -> RowDivider {
        self.color = color;
        self
    }

    /// Отступ начала линии от левого края, px (не дальше правого края).
    pub fn indent(mut self, indent: f32) -> RowDivider {
        self.indent = indent.max(0.0);
        self
    }

    /// Высота слота, px (по умолчанию [`ROW_DIVIDER_H`]).
    pub fn height(mut self, height: f32) -> RowDivider {
        self.height = height.max(0.0);
        self
    }
}

impl RenderOnce for RowDivider {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .w_full()
            .h(sizes::px(self.height))
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .child(div().flex_1().h(sizes::px(SURFACE_BORDER_W)).ml(sizes::px(self.indent)).bg(col(self.color)))
    }
}

/// Вторая строка статуса: точка тоном ([`Dot::decorative`]), зазор 4 и слово
/// 12.5 тоном — `status_second_line` egui-набора. При разделителе после слова
/// идёт зазор `separator_gap`, вертикальная черта 12 px `border_strong`
/// шириной `separator_width` и такой же зазор; без разделителя — только
/// ведущий зазор той же величины (хвост строки не прыгает).
///
/// Декорация внутри уже названной строки списка: отдельное имя слову не
/// заводят — его несёт имя строки вызывающего.
#[derive(gpui::IntoElement)]
pub struct StatusSecondLine {
    palette: Palette,
    tone: Tone,
    shown: SharedString,
    separator: bool,
    separator_gap: f32,
    separator_width: f32,
}

impl StatusSecondLine {
    /// Строка статуса: палитра, тон и показанное слово обязательны.
    /// По умолчанию разделитель есть, зазор 6, толщина черты 2 (как вызовы
    /// с этими числами в egui-наборе).
    pub fn new(palette: Palette, tone: Tone, shown: impl Into<SharedString>) -> StatusSecondLine {
        StatusSecondLine {
            palette,
            tone,
            shown: shown.into(),
            separator: true,
            separator_gap: STATUS_SEPARATOR_GAP,
            separator_width: STATUS_SEPARATOR_W,
        }
    }

    /// Вертикальная черта после слова: есть или нет (зазор остаётся в обоих случаях).
    pub fn separator(mut self, separator: bool) -> StatusSecondLine {
        self.separator = separator;
        self
    }

    /// Зазор по бокам черты (и вместо неё без черты), px.
    pub fn separator_gap(mut self, gap: f32) -> StatusSecondLine {
        self.separator_gap = gap.max(0.0);
        self
    }

    /// Толщина вертикальной черты, px.
    pub fn separator_width(mut self, width: f32) -> StatusSecondLine {
        self.separator_width = width.max(0.0);
        self
    }
}

impl RenderOnce for StatusSecondLine {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let color = tone_color(&palette, self.tone);
        let role = TextRole::new(STATUS_TEXT_SIZE);
        let mut line = div()
            .flex()
            .flex_row()
            .items_center()
            .flex_none()
            .child(Dot::decorative(palette, self.tone))
            .child(div().w(sizes::px(STATUS_DOT_GAP)).flex_none())
            .child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .font(role.font())
                    .text_size(role.size_px())
                    .text_color(col(color))
                    .child(self.shown.clone()),
            )
            .child(div().w(sizes::px(self.separator_gap)).flex_none());
        if self.separator {
            line = line
                .child(
                    div()
                        .w(sizes::px(self.separator_width))
                        .h(sizes::px(STATUS_SEPARATOR_H))
                        .flex_none()
                        .bg(col(palette.border_strong)),
                )
                .child(div().w(sizes::px(self.separator_gap)).flex_none());
        }
        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn palettes() -> [Palette; 2] {
        [Palette::new(false, Accent::BLUE), Palette::new(true, Accent::BLUE)]
    }

    /// Спокойная кромка — строго между `border` и `border_strong` по каждому
    /// каналу в обеих темах и не равна ни одному краю (как тест egui-набора).
    #[test]
    fn calm_border_sits_between_the_two_borders() {
        for p in palettes() {
            let calm = surface_border(&p);
            assert_ne!(calm.r, p.border.r);
            assert_ne!(calm.r, p.border_strong.r);
            for (value, edge, strong) in [
                (calm.r, p.border.r, p.border_strong.r),
                (calm.g, p.border.g, p.border_strong.g),
                (calm.b, p.border.b, p.border_strong.b),
            ] {
                assert!(
                    value > edge.min(strong) && value < edge.max(strong),
                    "канал {value} не между {edge}…{strong} (dark {})",
                    p.dark
                );
            }
        }
    }

    /// Гамма-середина на чистом чёрно-белом: linear(0)/linear(1) дают
    /// промежуточный серый, а не 0.5 по байтам.
    #[test]
    fn gamma_midpoint_matches_lerp_to_gamma() {
        let mid = srgb(linear(0.0) + (linear(1.0) - linear(0.0)) * 0.5);
        assert!((mid - srgb(0.5)).abs() < 0.001, "середина в линейном свете: {mid}");
        assert!(mid > 0.5 && mid < 1.0, "середина не между краями: {mid}");
        assert!((linear(0.0) - 0.0).abs() < 1e-6);
        assert!((linear(1.0) - 1.0).abs() < 1e-6);
        for v in [0.1, 0.25, 0.5, 0.75, 0.9] {
            assert!((srgb(linear(v)) - v).abs() < 0.002, "круг гаммы для {v}");
        }
    }

    /// Числа поверхностей — константы egui-набора (`surfaces_ext`).
    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn surface_numbers_match_anvil_ui() {
        assert_eq!(SURFACE_BORDER_W, 1.0);
        assert_eq!(ROW_DIVIDER_H, 9.0);
        assert_eq!(STATUS_SEPARATOR_H, 12.0);
        assert_eq!(STATUS_SEPARATOR_GAP, 6.0);
        assert_eq!(STATUS_SEPARATOR_W, 2.0);
        assert_eq!(STATUS_DOT_GAP, 4.0);
        assert_eq!(STATUS_TEXT_SIZE, 12.5);
        assert_eq!(sizes::RADIUS_CARD, 10.0);
    }

    /// Групповая поверхность: заливка `card`, спокойная кромка, радиус
    /// карточки, поля по умолчанию нулевые.
    #[test]
    fn group_surface_keeps_card_tokens() {
        for p in palettes() {
            let group = GroupSurface::new(p);
            assert_eq!(group.frame.fill, p.card);
            assert_eq!(group.frame.stroke, surface_border(&p));
            assert_eq!(group.frame.corner, sizes::RADIUS_CARD);
            assert_eq!(group.frame.margin_x, 0.0);
            assert_eq!(group.frame.margin_y, 0.0);
            let padded = GroupSurface::new(p).padding_x(16.0).padding_y(6.0);
            assert_eq!(padded.frame.margin_x, 16.0);
            assert_eq!(padded.frame.margin_y, 6.0);
        }
    }

    /// Кадр хранит поля вызывающего как есть; отрицательные прижаты к нулю.
    #[test]
    fn surface_frame_clamps_margins() {
        let p = Palette::new(false, Accent::BLUE);
        let frame = SurfaceFrame::new(p.card, surface_border(&p), sizes::RADIUS_CARD, 14.0, 6.0);
        assert_eq!(frame.margin_x, 14.0);
        assert_eq!(frame.margin_y, 6.0);
        assert_eq!(frame.corner, 10.0);
        let clamped = SurfaceFrame::new(p.card, p.border, 10.0, -3.0, -1.0);
        assert_eq!(clamped.margin_x, 0.0);
        assert_eq!(clamped.margin_y, 0.0);
    }

    /// Разделители: по умолчанию тон спокойной кромки; отступ и высота слота.
    #[test]
    fn dividers_take_their_geometry() {
        let p = Palette::new(false, Accent::BLUE);
        let inset = InsetDivider::new(p);
        assert_eq!(inset.color, surface_border(&p));
        assert_eq!(inset.margin_x, 0.0);
        let row = RowDivider::new(p);
        assert_eq!(row.color, surface_border(&p));
        assert_eq!(row.height, 9.0);
        let custom = RowDivider::new(p).indent(12.0).height(12.0).color(p.border);
        assert_eq!(custom.indent, 12.0);
        assert_eq!(custom.height, 12.0);
        assert_eq!(custom.color, p.border);
    }

    /// Статус: разделитель по умолчанию есть (зазор 6, черта 2), строитель
    /// гасит черту, но зазор в рендере остаётся всегда — геометрия строки
    /// от флага не прыгает (порядок детей это фиксирует).
    #[test]
    fn status_line_defaults_and_toggles() {
        let p = Palette::new(false, Accent::BLUE);
        let line = StatusSecondLine::new(p, Tone::Success, "Свободно");
        assert!(line.separator);
        assert_eq!(line.separator_gap, 6.0);
        assert_eq!(line.separator_width, 2.0);
        assert_eq!(&*line.shown, "Свободно");
        let bare = StatusSecondLine::new(p, Tone::Success, "Свободно").separator(false).separator_gap(16.0);
        assert!(!bare.separator);
        assert_eq!(bare.separator_gap, 16.0);
        assert_eq!(tone_color(&p, Tone::Success), p.success);
        assert_eq!(tone_color(&p, Tone::Neutral), p.weak);
        assert_eq!(tone_color(&p, Tone::Accent), p.accent_text);
    }
}
