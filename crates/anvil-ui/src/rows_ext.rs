//! Строки списков с закреплёнными правыми зонами: универсальные варианты
//! строки списка (с inset и смещением полоски выбранного), кнопка-значок
//! по готовому прямоугольнику, правый рельс с колонками и двухстрочные
//! подписи. Рисование — из палитры и существующих примитивов набора;
//! модель данных и клик-действия остаются у программы: эти функции только
//! рисуют и сообщают, что нажали (клик или Enter/Space в фокусе).

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind,
    Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::icons::{self, Icon};
use crate::theme::{Palette, radius};
use crate::widgets;

/// Активация кастомной кнопки с клавиатуры: Enter/Space при фокусе.
pub fn keyboard_activated(ui: &Ui, resp: &Response) -> bool {
    resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space))
}

/// Текст в одну строку не шире `max_w`: что не влезло — многоточием.
pub fn fit_to_width(ui: &Ui, s: &str, font: FontId, max_w: f32) -> String {
    let fits = |text: &str| {
        ui.painter().layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER).size().x <= max_w
    };
    if fits(s) || max_w < 20.0 {
        return s.to_string();
    }
    let mut cut: String = s.chars().take(s.chars().count().saturating_sub(1)).collect();
    while !cut.is_empty() && !fits(&format!("{cut}…")) {
        cut.pop();
    }
    format!("{cut}…")
}

/// Текст в одну строку не шире `max_w` с обрезкой **середины**: голова и хвост
/// строки остаются, промежуток заменяется «…» — длинный хост или путь виден с
/// обоих краёв. Строка целиком, если влезает; иначе с каждого края снимается по
/// паре символов до влезания, но не меньше трёх символов с края. При тесном
/// бюджете (`max_w < 20`) остаётся строка целиком, как у [`fit_to_width`].
pub fn fit_to_width_middle(ui: &Ui, s: &str, font: FontId, max_w: f32) -> String {
    let fits = |text: &str| {
        ui.painter().layout_no_wrap(text.to_string(), font.clone(), Color32::PLACEHOLDER).size().x <= max_w
    };
    if fits(s) || max_w < 20.0 {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= 6 {
        return s.to_string();
    }
    let candidate_for = |keep: usize| {
        let head: String = chars[..keep / 2].iter().collect();
        let tail: String = chars[chars.len() - (keep - keep / 2)..].iter().collect();
        format!("{head}…{tail}")
    };
    let mut keep = chars.len();
    while keep > 6 {
        keep -= 2;
        let candidate = candidate_for(keep);
        if fits(&candidate) {
            return candidate;
        }
    }
    candidate_for(6)
}

/// Силуэт праздничной маски: цельный, с вырезами глаз. Вырезы рисуются
/// цветом `bg` — пиктограмма лежит на непрозрачной поверхности строки.
pub fn paint_mask(painter: &Painter, centre: Pos2, size: f32, color: Color32, bg: Color32) {
    let (cx, cy) = (centre.x, centre.y);
    let w = size;
    let h = size * 0.58;
    // Боковые острия.
    for side in [-1.0f32, 1.0] {
        let tip = cx + side * w * 0.50;
        let base = cx + side * w * 0.38;
        painter.add(egui::Shape::convex_polygon(
            vec![egui::pos2(base, cy - h * 0.18), egui::pos2(tip, cy - h * 0.05), egui::pos2(base, cy + h * 0.30)],
            color,
            Stroke::NONE,
        ));
    }
    // Полотно маски.
    painter.add(egui::Shape::ellipse_filled(centre, Vec2::new(w * 0.44, h * 0.5), color));
    // Выемка сверху по центру.
    painter.add(egui::Shape::ellipse_filled(egui::pos2(cx, cy - h * 0.48), Vec2::new(w * 0.10, h * 0.12), bg));
    // Два выреза глаз.
    for side in [-1.0f32, 1.0] {
        painter.add(egui::Shape::ellipse_filled(
            egui::pos2(cx + side * w * 0.18, cy),
            Vec2::new(w * 0.10, h * 0.16),
            bg,
        ));
    }
}

/// Глиф кнопки-значка: готовая пиктограмма набора или своя отрисовка.
/// Своя получает painter, прямоугольник глифа, выбранный цвет и признак
/// «под курсором или в фокусе» — по нему, например, выбирается фон вырезов.
#[derive(Clone, Copy)]
pub enum Glyph<'a> {
    Icon(Icon),
    Paint(&'a dyn Fn(&Painter, Rect, Color32, bool)),
}

/// Кнопка-значок по готовому прямоугольнику: геометрию зоны считает
/// вызывающий. `enabled = false` — приглушена (`faint`) и не срабатывает;
/// `dimmed = true` при этом кликабельна, но глиф тише, а курсор обычный
/// (действие, которое нельзя обещать, но нужно объяснить). `selected`
/// задаёт состояние для диктора у раскрывающихся кнопок.
pub struct IconButtonSpec<'a> {
    pub rect: Rect,
    pub id: egui::Id,
    pub label: &'a str,
    pub tip: &'a str,
    pub enabled: bool,
    pub dimmed: bool,
    pub selected: Option<bool>,
    pub glyph_size: f32,
    pub glyph: Glyph<'a>,
}

/// Одна кнопка-значок по спецификации: фон под курсором и в фокусе (только
/// у включённой), рамка фокуса, подсказка она же доступное имя. Возвращает
/// активацию — клик или Enter/Space при фокусе.
pub fn icon_button_rect(ui: &mut Ui, p: &Palette, spec: &IconButtonSpec<'_>) -> bool {
    let resp = ui.interact(spec.rect, spec.id, Sense::click());
    let active = resp.hovered() || resp.has_focus();
    if active && spec.enabled {
        ui.painter().rect_filled(spec.rect, CornerRadius::same(radius::CONTROL), p.hover);
    }
    let glyph_color = if !spec.enabled {
        p.faint
    } else if spec.dimmed {
        if active { p.weak } else { p.faint }
    } else if active {
        p.text
    } else {
        p.weak
    };
    let glyph_rect = Rect::from_center_size(spec.rect.center(), Vec2::splat(spec.glyph_size));
    match &spec.glyph {
        Glyph::Icon(icon) => icons::paint(ui.painter(), glyph_rect, *icon, glyph_color),
        Glyph::Paint(paint) => paint(ui.painter(), glyph_rect, glyph_color, active),
    }
    widgets::focus_ring(ui, spec.rect, &resp, radius::CONTROL);
    let resp = resp
        .on_hover_cursor(if spec.enabled && !spec.dimmed { CursorIcon::PointingHand } else { CursorIcon::Default })
        .on_hover_text(spec.tip.to_string());
    let clicked = spec.enabled && (resp.clicked() || keyboard_activated(ui, &resp));
    match spec.selected {
        Some(selected) => {
            resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, spec.enabled, selected, spec.label))
        }
        None => resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, spec.enabled, spec.label)),
    }
    clicked
}

/// Геометрия правого рельса строки: от правого края — резерв (`right_reserve`),
/// слот раскрытия, кнопка действия, колонка метки; между зонами `gap`,
/// до текста — `text_gap`. Зоны закреплены: отсутствующее содержимое место
/// не сдвигает.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailGeometry {
    pub right_reserve: f32,
    pub expand_w: f32,
    pub action_w: f32,
    pub digit_w: f32,
    pub gap: f32,
    pub text_gap: f32,
}

impl Default for RailGeometry {
    fn default() -> Self {
        Self { right_reserve: 14.0, expand_w: 28.0, action_w: 32.0, digit_w: 20.0, gap: 4.0, text_gap: 8.0 }
    }
}

/// Прямоугольники рельса по строке и её исход: правый край текстовой зоны
/// (текст строки заканчивается за `text_gap` до колонки метки), нажата ли
/// кнопка действия, нажали ли раскрытие.
#[derive(Debug, Clone, Copy)]
pub struct RailRects {
    pub digit: Rect,
    pub action_slot: Rect,
    pub expand_slot: Rect,
    pub text_right: f32,
}

/// Геометрия рельса по прямоугольнику строки.
pub fn rail_rects(row_rect: Rect, geometry: &RailGeometry) -> RailRects {
    let right = row_rect.right() - geometry.right_reserve;
    let expand_slot = Rect::from_min_size(
        egui::pos2(right - geometry.expand_w, row_rect.top()),
        Vec2::new(geometry.expand_w, row_rect.height()),
    );
    let action_slot = Rect::from_min_size(
        egui::pos2(expand_slot.left() - geometry.gap - geometry.action_w, row_rect.top()),
        Vec2::new(geometry.action_w, row_rect.height()),
    );
    let digit = Rect::from_min_size(
        egui::pos2(action_slot.left() - geometry.gap - geometry.digit_w, row_rect.top()),
        Vec2::new(geometry.digit_w, row_rect.height()),
    );
    RailRects { digit, action_slot, expand_slot, text_right: digit.left() - geometry.text_gap }
}

/// Колонка метки рельса: короткое значение (цифра) и готовая доступная
/// подпись целиком — собирает вызывающий.
#[derive(Debug, Clone)]
pub struct DigitMark {
    pub value: usize,
    pub label: String,
}

/// Кнопка действия рельса: подпись и подсказка готовые, глиф — пиктограмма
/// или своя отрисовка. `dimmed` — приглушённая, но кликабельная.
#[derive(Clone)]
pub struct RailAction<'a> {
    pub enabled: bool,
    pub dimmed: bool,
    pub label: String,
    pub tip: String,
    pub glyph_size: f32,
    pub glyph: Glyph<'a>,
}

/// Кнопка раскрытия рельса: состояние и готовая подпись.
#[derive(Debug, Clone)]
pub struct ExpandMark {
    pub expanded: bool,
    pub label: String,
}

/// Id элементов рельса — задаёт вызывающий, чтобы не менять привычные
/// persistent id программы.
#[derive(Debug, Clone, Copy)]
pub struct RailIds {
    pub digit: egui::Id,
    pub action: egui::Id,
    pub expand: egui::Id,
}

/// Исход рельса: правый край текста и два нажатия — что делать с ними,
/// решает вызывающий.
#[derive(Debug, Clone, Copy)]
pub struct RailOutcome {
    pub text_right: f32,
    pub action_clicked: bool,
    pub expand_clicked: bool,
}

/// Правый рельс строки целиком: метка-цифра (только цифра на экране,
/// подпись — подсказка и доступное имя), кнопка действия и кнопка
/// раскрытия (пиктограммы `ChevronUp`/`ArrowDown` 16 в слоте раскрытия).
#[allow(clippy::too_many_arguments)]
pub fn rail(
    ui: &mut Ui,
    p: &Palette,
    geometry: &RailGeometry,
    row_rect: Rect,
    ids: &RailIds,
    digit: Option<&DigitMark>,
    action: Option<&RailAction<'_>>,
    expand: Option<&ExpandMark>,
) -> RailOutcome {
    let rects = rail_rects(row_rect, geometry);
    if let Some(digit) = digit {
        ui.painter().text(
            rects.digit.center(),
            Align2::CENTER_CENTER,
            digit.value.to_string(),
            FontId::monospace(13.0),
            p.weak,
        );
        ui.interact(rects.digit, ids.digit, Sense::hover())
            .on_hover_text(digit.label.as_str())
            .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, digit.label.clone()));
    }
    let action_clicked = if let Some(action) = action {
        let button = Rect::from_center_size(rects.action_slot.center(), Vec2::splat(geometry.action_w));
        icon_button_rect(
            ui,
            p,
            &IconButtonSpec {
                rect: button,
                id: ids.action,
                label: &action.label,
                tip: &action.tip,
                enabled: action.enabled,
                dimmed: action.dimmed,
                selected: None,
                glyph_size: action.glyph_size,
                glyph: action.glyph,
            },
        )
    } else {
        false
    };
    let expand_clicked = if let Some(mark) = expand {
        let button = Rect::from_center_size(rects.expand_slot.center(), Vec2::splat(geometry.expand_w));
        icon_button_rect(
            ui,
            p,
            &IconButtonSpec {
                rect: button,
                id: ids.expand,
                label: &mark.label,
                tip: &mark.label,
                enabled: true,
                dimmed: false,
                selected: Some(mark.expanded),
                glyph_size: 16.0,
                glyph: Glyph::Icon(if mark.expanded { Icon::ChevronUp } else { Icon::ArrowDown }),
            },
        )
    } else {
        false
    };
    RailOutcome { text_right: rects.text_right, action_clicked, expand_clicked }
}

/// Две строки текста: имя сверху, ниже статусы/счётчик одной метрикой
/// (точка цвета и подпись 12,5); без второй строки имя центрируется по
/// высоте. `mono` — моноширинный хвост справа во второй строке, не шире
/// 150 и с зазором 12 от статусов. Возвращает прямоугольник имени.
#[allow(clippy::too_many_arguments)]
pub fn two_line_text(
    ui: &mut Ui,
    p: &Palette,
    area: Rect,
    name: &str,
    name_font: FontId,
    name_color: Color32,
    items: &[(String, Color32)],
    mono: Option<&str>,
) -> Rect {
    let name_w = area.width().max(20.0);
    let fitted = fit_to_width(ui, name, name_font.clone(), name_w);
    let name_galley = ui.painter().layout_no_wrap(fitted, name_font, name_color);
    let second_h = 16.0;
    let has_second = !items.is_empty() || mono.is_some_and(|m| !m.is_empty());
    let total = name_galley.size().y + if has_second { 2.0 + second_h } else { 0.0 };
    let top = area.center().y - total / 2.0;
    let name_pos = egui::pos2(area.left(), top);
    ui.painter().galley(name_pos, name_galley.clone(), name_color);
    let name_rect = Rect::from_min_size(name_pos, name_galley.size());
    if !has_second {
        return name_rect;
    }
    let y = top + name_galley.size().y + 2.0;
    let mut x = area.left();
    let mut mono_left = area.right();
    if let Some(mono) = mono.filter(|m| !m.is_empty()) {
        let mono_font = FontId::monospace(12.5);
        let max_w = 150.0_f32.min((area.right() - x - 12.0).max(0.0));
        if max_w >= 20.0 {
            let fitted = fit_to_width(ui, mono, mono_font.clone(), max_w);
            let galley = ui.painter().layout_no_wrap(fitted, mono_font, p.weak);
            let left = area.right() - galley.size().x;
            ui.painter().galley(egui::pos2(left, y + (16.0 - galley.size().y) / 2.0), galley.clone(), p.weak);
            mono_left = left - 12.0;
        }
    }
    for (label, color) in items {
        let font = FontId::proportional(12.5);
        let text_w = ui.painter().layout_no_wrap(label.clone(), font.clone(), *color).size().x;
        let item_w = 11.0 + text_w;
        if x + item_w > mono_left.min(area.right()) {
            break;
        }
        ui.painter().circle_filled(egui::pos2(x + 2.5, y + 8.0), 2.5, *color);
        let galley = ui.painter().layout_no_wrap(label.clone(), font, *color);
        ui.painter().galley(egui::pos2(x + 11.0, y + (16.0 - galley.size().y) / 2.0), galley, *color);
        x += item_w + 10.0;
    }
    name_rect
}

/// Как строка получает прямоугольник и ответ: выделена сразу при раскладке
/// (клик по ней — без явного id) или явным id поверх занятого места, как
/// базовая [`crate::widgets::list_row`].
#[derive(Debug, Clone, Copy)]
pub enum RowHost {
    Allocated,
    ExplicitId(egui::Id),
}

/// Строка списка на всю ширину: фон, полоска выбранного и ответ. Настройки
/// фона: `inset` — подсветка уже прямоугольника строки (групповые строки
/// сидят внутри поверхности с отступом 1); `corner` — скругление заливки;
/// `always_fill` — рисовать фон и без курсора/выбора (отдельная карточка),
/// `stroke` — кромка такой карточки (цвет считает вызывающий);
/// `stripe_center_offset` — центр полоски от левого края строки.
#[derive(Debug, Clone, Copy)]
pub struct ListRowSpec<'a> {
    pub host: RowHost,
    pub height: f32,
    pub label: &'a str,
    pub selected: bool,
    pub inset: f32,
    pub corner: u8,
    pub always_fill: bool,
    pub stroke: Option<Color32>,
    pub stripe_center_offset: f32,
}

impl<'a> ListRowSpec<'a> {
    /// Строка, выделяемая при раскладке; фон — только выбранная или под
    /// курсором, полоска у левого края (как у базовой строки набора).
    pub fn allocated(height: f32, label: &'a str, selected: bool) -> Self {
        Self {
            host: RowHost::Allocated,
            height,
            label,
            selected,
            inset: 0.0,
            corner: radius::CONTROL,
            always_fill: false,
            stroke: None,
            stripe_center_offset: 1.5,
        }
    }

    /// Строка с явным id поверх занятого места: подсветка не гаснет над
    /// кнопками внутри строки (под курсором — по прямоугольнику, а не по
    /// ответу строки).
    pub fn explicit(id: egui::Id, height: f32, label: &'a str, selected: bool) -> Self {
        Self { host: RowHost::ExplicitId(id), ..Self::allocated(height, label, selected) }
    }
}

/// Ответ строки и её фоновая заливка — фон нужен вызывающему под
/// собственными вырезами и плитками поверх строки.
pub struct ListRowOutcome {
    pub response: Response,
    pub background: Color32,
}

/// Универсальная строка списка: выбранная — `raised` и полоска акцента
/// 3×28 у левого края, под курсором — `hover`. Строка не берёт фокус
/// клавиатуры: по строкам ходит сам список, а Tab ведёт к кнопкам строки.
pub fn list_row(ui: &mut Ui, p: &Palette, spec: &ListRowSpec<'_>) -> ListRowOutcome {
    let (rect, response, hovered) = match spec.host {
        RowHost::Allocated => {
            let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), spec.height), Sense::CLICK);
            let hovered = response.hovered();
            (rect, response, hovered)
        }
        RowHost::ExplicitId(id) => {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), spec.height), Sense::hover());
            let response = ui.interact(rect, id, Sense::CLICK);
            let hovered = ui.rect_contains_pointer(rect);
            (rect, response, hovered)
        }
    };
    let background = if spec.selected {
        p.raised
    } else if hovered {
        p.hover
    } else {
        p.card
    };
    if spec.always_fill || spec.selected || hovered {
        ui.painter().rect_filled(rect.shrink(spec.inset), CornerRadius::same(spec.corner), background);
    }
    if let Some(color) = spec.stroke {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            CornerRadius::same(spec.corner),
            Stroke::new(1.0, color),
            StrokeKind::Inside,
        );
    }
    if spec.selected {
        let stripe = Rect::from_center_size(
            egui::pos2(rect.left() + spec.stripe_center_offset, rect.center().y),
            Vec2::new(3.0, 28.0),
        );
        ui.painter().rect_filled(stripe, CornerRadius::same(2), p.accent);
    }
    response.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, spec.selected, spec.label));
    ListRowOutcome { response, background }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::theme::{Accent, ThemeChoice};
    use eframe::egui::{self, Event, FullOutput, Key, Modifiers, PointerButton, RawInput, Shape};

    const SCREEN: Vec2 = Vec2::new(460.0, 360.0);

    /// Окно с темой набора и включённым деревом доступности: так проверяются имена и состояние.
    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        crate::install(&ctx, Accent::BLUE, ThemeChoice::Light);
        ctx.enable_accesskit();
        ctx
    }

    fn palette() -> Palette {
        Palette::new(false, Accent::BLUE)
    }

    /// Один кадр окна `SCREEN` с событиями `events`.
    fn run(ctx: &egui::Context, events: Vec<Event>, mut add: impl FnMut(&mut Ui)) -> FullOutput {
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| add(ui));
        output.textures_delta.clear();
        output
    }

    fn pressed(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    /// Щелчок `button` в `pos`: подвести, нажать, отпустить — три кадра.
    fn click_at(pos: Pos2, button: PointerButton) -> [Vec<Event>; 3] {
        let event = |pressed| Event::PointerButton { pos, button, pressed, modifiers: Modifiers::NONE };
        [vec![Event::PointerMoved(pos)], vec![event(true)], vec![event(false)]]
    }

    /// Что диктор получает про виджет `id`: имя (у метки — значение), выбранность, выключенность.
    struct Said {
        name: Option<String>,
        selected: Option<bool>,
        disabled: bool,
    }

    fn said(output: &FullOutput, id: egui::Id) -> Said {
        use egui::accesskit::Toggled;
        let update = output.platform_output.accesskit_update.as_ref().expect("дерево доступности");
        let node = update
            .nodes
            .iter()
            .find(|(node_id, _)| *node_id == id.accesskit_id())
            .map(|(_, node)| node)
            .expect("виджет в дереве доступности");
        Said {
            name: node.label().or_else(|| node.value()).map(str::to_string),
            selected: node.toggled().map(|toggled| toggled == Toggled::True),
            disabled: node.is_disabled(),
        }
    }

    /// Заливка акцента на экране — полоса выбранной строки.
    fn accent_stripe(output: &FullOutput, p: &Palette) -> Rect {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Rect(rect) if rect.fill == p.accent => Some(rect.rect),
                _ => None,
            })
            .expect("полоса акцента не нарисована")
    }

    /// Строка 65 с двумя строками текста и 44 обычная стоят друг под другом; у выбранной полоса
    /// 3×28 у левого края, диктору — имя и выбранность.
    #[test]
    fn a_two_line_row_with_the_stripe_is_65_and_a_plain_row_is_44() {
        let ctx = context();
        let p = palette();
        let (mut rows, mut ids) = ([Rect::NOTHING; 2], [egui::Id::NULL; 2]);
        let output = run(&ctx, vec![], |ui| {
            let first = list_row(ui, &p, &ListRowSpec::allocated(65.0, "Браузер", true));
            rows[0] = first.response.rect;
            ids[0] = first.response.id;
            let area = first.response.rect.shrink2(Vec2::new(12.0, 6.0));
            two_line_text(
                ui,
                &p,
                area,
                "Браузер",
                FontId::proportional(14.0),
                p.text,
                &[("Личный".to_string(), p.success)],
                Some("88 мс"),
            );
            let second = list_row(ui, &p, &ListRowSpec::allocated(44.0, "Профиль", false));
            rows[1] = second.response.rect;
            ids[1] = second.response.id;
        });
        assert_eq!(rows[0].height(), 65.0);
        assert_eq!(rows[1].height(), 44.0);
        assert!(rows[1].top() >= rows[0].bottom(), "вторая строка налезла на первую");
        assert!(rows[1].top() - rows[0].bottom() < 12.0, "строки разъехались");
        let stripe = accent_stripe(&output, &p);
        assert!((stripe.width() - 3.0).abs() < 0.01, "полоса шириной {}: {stripe:?}", stripe.width());
        assert!((stripe.height() - 28.0).abs() < 0.01, "полоса высотой {}: {stripe:?}", stripe.height());
        assert!((stripe.center().x - (rows[0].left() + 1.5)).abs() < 0.01, "полоса не у левого края: {stripe:?}");
        assert!((stripe.center().y - rows[0].center().y).abs() < 0.01, "полоса не по центру строки");
        let selected = said(&output, ids[0]);
        assert_eq!(selected.name.as_deref(), Some("Браузер"));
        assert_eq!(selected.selected, Some(true));
        assert_eq!(said(&output, ids[1]).selected, Some(false));
    }

    /// Щелчок по строке (плитке) отдаётся строке, правый щелчок виден отдельно: по нему открывают
    /// папку, а не выбирают.
    #[test]
    fn the_row_tells_the_tile_click_from_the_right_click() {
        let ctx = context();
        let p = palette();
        fn frame(ctx: &egui::Context, p: &Palette, events: Vec<Event>) -> (Rect, bool, bool) {
            let mut seen = (Rect::NOTHING, false, false);
            run(ctx, events, |ui| {
                let row = list_row(ui, p, &ListRowSpec::allocated(44.0, "Браузер", false));
                seen = (row.response.rect, row.response.clicked(), row.response.secondary_clicked());
            });
            seen
        }
        let (rect, clicked, right) = frame(&ctx, &p, vec![]);
        assert!(!clicked && !right, "без щелчка строка что-то сообщила");
        let [moved, down, up] = click_at(rect.center(), PointerButton::Primary);
        frame(&ctx, &p, moved);
        frame(&ctx, &p, down);
        let (_, clicked, right) = frame(&ctx, &p, up);
        assert!(clicked && !right, "левая кнопка по плитке: clicked {clicked}, right {right}");
        let [moved, down, up] = click_at(rect.center(), PointerButton::Secondary);
        frame(&ctx, &p, moved);
        frame(&ctx, &p, down);
        let (_, clicked, right) = frame(&ctx, &p, up);
        assert!(right && !clicked, "правая кнопка по плитке: clicked {clicked}, right {right}");
    }

    /// Рельс держит слоты строки выбора (параметры вызова): цифра 20, маска 32,
    /// шеврон 28, резерв 14, зазоры 4 между зонами и 8 до текста.
    #[test]
    fn the_rail_keeps_the_row_slots() {
        let row = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(416.0, 44.0));
        let geometry = RailGeometry {
            right_reserve: 14.0,
            expand_w: 28.0,
            action_w: 32.0,
            digit_w: 20.0,
            gap: 4.0,
            text_gap: 8.0,
        };
        let rects = rail_rects(row, &geometry);
        assert_eq!(rects.expand_slot.width(), 28.0);
        assert_eq!(rects.action_slot.width(), 32.0);
        assert_eq!(rects.digit.width(), 20.0);
        assert_eq!(rects.expand_slot.height(), 44.0);
        assert!(
            (rects.expand_slot.right() - (row.right() - 14.0)).abs() < 0.01,
            "резерв справа: {:?}",
            rects.expand_slot
        );
        assert!((rects.expand_slot.left() - rects.action_slot.right() - 4.0).abs() < 0.01, "зазор маска/шеврон");
        assert!((rects.action_slot.left() - rects.digit.right() - 4.0).abs() < 0.01, "зазор цифра/маска");
        assert!((rects.digit.left() - rects.text_right - 8.0).abs() < 0.01, "зазор текст/цифра");
    }

    #[derive(Debug)]
    struct RailCall {
        action_clicked: bool,
        expand_clicked: bool,
    }

    fn rail_ids() -> RailIds {
        RailIds {
            digit: egui::Id::new("rail-digit"),
            action: egui::Id::new("rail-action"),
            expand: egui::Id::new("rail-expand"),
        }
    }

    /// Один кадр рельса строки с цифрой, маской и шевроном; `expanded` — состояние шеврона.
    fn rail_frame(
        ctx: &egui::Context,
        p: &Palette,
        events: Vec<Event>,
        enabled: bool,
        expanded: bool,
    ) -> (RailCall, FullOutput) {
        let row = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(416.0, 44.0));
        let ids = rail_ids();
        let digit = DigitMark { value: 2, label: "Второй браузер".to_string() };
        let action = RailAction {
            enabled,
            dimmed: false,
            label: "Приватный запуск".to_string(),
            tip: "Приватный запуск".to_string(),
            glyph_size: 18.0,
            glyph: Glyph::Icon(Icon::Lock),
        };
        let expand = ExpandMark { expanded, label: "Показать профили".to_string() };
        let mut call = RailCall { action_clicked: false, expand_clicked: false };
        let output = run(ctx, events, |ui| {
            let outcome = rail(ui, p, &RailGeometry::default(), row, &ids, Some(&digit), Some(&action), Some(&expand));
            call = RailCall { action_clicked: outcome.action_clicked, expand_clicked: outcome.expand_clicked };
        });
        (call, output)
    }

    /// Маска и шеврон — разные цели: маска запускает, шеврон только раскрывает и строку не запускает;
    /// диктору цифра говорит своё полное имя, а шеврон — состояние раскрытия.
    #[test]
    fn the_mask_and_the_chevron_are_separate_targets() {
        let ctx = context();
        let p = palette();
        let row = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(416.0, 44.0));
        let rects = rail_rects(row, &RailGeometry::default());
        let (call, output) = rail_frame(&ctx, &p, vec![], true, false);
        assert!(!call.action_clicked && !call.expand_clicked, "без нажатий рельс что-то сообщил");
        assert_eq!(said(&output, rail_ids().digit).name.as_deref(), Some("Второй браузер"));
        assert_eq!(said(&output, rail_ids().action).name.as_deref(), Some("Приватный запуск"));
        assert_eq!(said(&output, rail_ids().expand).selected, Some(false));
        let [moved, down, up] = click_at(rects.action_slot.center(), PointerButton::Primary);
        rail_frame(&ctx, &p, moved, true, false);
        rail_frame(&ctx, &p, down, true, false);
        let (call, _) = rail_frame(&ctx, &p, up, true, false);
        assert!(call.action_clicked && !call.expand_clicked, "маска: {call:?}");
        let [moved, down, up] = click_at(rects.expand_slot.center(), PointerButton::Primary);
        rail_frame(&ctx, &p, moved, true, false);
        rail_frame(&ctx, &p, down, true, false);
        let (call, _) = rail_frame(&ctx, &p, up, true, false);
        assert!(call.expand_clicked && !call.action_clicked, "шеврон запустил строку: {call:?}");
        let (_, output) = rail_frame(&ctx, &p, vec![], true, true);
        assert_eq!(said(&output, rail_ids().expand).selected, Some(true), "открытый шеврон не выбран для диктора");
    }

    /// Выключенная маска не срабатывает по щелчку и говорит диктору, что выключена.
    #[test]
    fn a_disabled_mask_ignores_the_click_and_says_it_is_off() {
        let ctx = context();
        let p = palette();
        let row = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(416.0, 44.0));
        let rects = rail_rects(row, &RailGeometry::default());
        let [moved, down, up] = click_at(rects.action_slot.center(), PointerButton::Primary);
        rail_frame(&ctx, &p, moved, false, false);
        rail_frame(&ctx, &p, down, false, false);
        let (call, output) = rail_frame(&ctx, &p, up, false, false);
        assert!(!call.action_clicked, "выключенная маска сработала");
        assert!(said(&output, rail_ids().action).disabled, "выключенная маска не сказала об этом диктору");
    }

    /// Кнопка-значок: зона и глиф — параметрами вызова; включённая срабатывает по щелчку.
    #[test]
    fn the_icon_button_fires_on_a_click_in_the_zone_it_is_given() {
        let ctx = context();
        let p = palette();
        let zone = Rect::from_min_size(Pos2::new(24.0, 24.0), Vec2::splat(28.0));
        let glyph = Cell::new(Rect::NOTHING);
        let (clicked, _) = icon_frame(&ctx, &p, vec![], true, zone, &glyph);
        assert!(!clicked, "до щелчка кнопка сработала");
        assert_eq!(glyph.get(), Rect::from_center_size(zone.center(), Vec2::splat(18.0)), "глиф не 18 по центру зоны");
        let [moved, down, up] = click_at(zone.center(), PointerButton::Primary);
        icon_frame(&ctx, &p, moved, true, zone, &glyph);
        icon_frame(&ctx, &p, down, true, zone, &glyph);
        let (clicked, output) = icon_frame(&ctx, &p, up, true, zone, &glyph);
        assert!(clicked, "включённая кнопка не сработала");
        assert_eq!(said(&output, egui::Id::new("mask")).name.as_deref(), Some("Приватный запуск"));
    }

    /// Выключенная кнопка-значок молчит и на щелчок, и для диктора.
    #[test]
    fn a_disabled_icon_button_ignores_the_click() {
        let ctx = context();
        let p = palette();
        let zone = Rect::from_min_size(Pos2::new(24.0, 24.0), Vec2::splat(28.0));
        let glyph = Cell::new(Rect::NOTHING);
        let [moved, down, up] = click_at(zone.center(), PointerButton::Primary);
        icon_frame(&ctx, &p, moved, false, zone, &glyph);
        icon_frame(&ctx, &p, down, false, zone, &glyph);
        let (clicked, output) = icon_frame(&ctx, &p, up, false, zone, &glyph);
        assert!(!clicked, "выключенная кнопка сработала");
        assert!(said(&output, egui::Id::new("mask")).disabled, "выключенная кнопка не сказала об этом диктору");
    }

    /// Кнопка-значок в фокусе нажимается Enter и Space — тем же путём, что и щелчком.
    #[test]
    fn the_icon_button_answers_enter_and_space_in_focus() {
        let ctx = context();
        let p = palette();
        let zone = Rect::from_min_size(Pos2::new(24.0, 24.0), Vec2::splat(28.0));
        let glyph = Cell::new(Rect::NOTHING);
        icon_frame(&ctx, &p, vec![], true, zone, &glyph);
        for key in [Key::Enter, Key::Space] {
            ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("mask")));
            icon_frame(&ctx, &p, vec![], true, zone, &glyph);
            let (clicked, output) = icon_frame(&ctx, &p, vec![pressed(key)], true, zone, &glyph);
            assert!(clicked, "{key:?} в фокусе не нажал кнопку");
            assert!(!said(&output, egui::Id::new("mask")).disabled);
        }
    }

    /// Кнопка-значок по спецификации: зона 28 на 28, глиф 18 по центру.
    fn icon_frame(
        ctx: &egui::Context,
        p: &Palette,
        events: Vec<Event>,
        enabled: bool,
        zone: Rect,
        glyph: &Cell<Rect>,
    ) -> (bool, FullOutput) {
        let mut clicked = false;
        let output = run(ctx, events, |ui| {
            let paint = |_: &Painter, rect: Rect, _: Color32, _: bool| glyph.set(rect);
            clicked = icon_button_rect(
                ui,
                p,
                &IconButtonSpec {
                    rect: zone,
                    id: egui::Id::new("mask"),
                    label: "Приватный запуск",
                    tip: "Приватный запуск",
                    enabled,
                    dimmed: false,
                    selected: None,
                    glyph_size: 18.0,
                    glyph: Glyph::Paint(&paint),
                },
            );
        });
        (clicked, output)
    }

    /// Обрезка конца строки: длинное имя влезает в бюджет многоточием с конца, короткое не меняется,
    /// при тесном бюджете текст остаётся целым, а не превращается в пустое многоточие.
    #[test]
    fn a_long_text_is_cut_to_the_width_budget() {
        let ctx = context();
        const LONG: &str = "Очень длинное имя браузера с профилем и ещё хвост";
        let font = FontId::proportional(14.0);
        let mut cut = (String::new(), String::new(), String::new(), 0.0_f32);
        run(&ctx, vec![], |ui| {
            cut.0 = fit_to_width(ui, LONG, font.clone(), 120.0);
            cut.1 = fit_to_width(ui, "Коротко", font.clone(), 400.0);
            cut.2 = fit_to_width(ui, LONG, font.clone(), 10.0);
            cut.3 = ui.painter().layout_no_wrap(cut.0.clone(), font.clone(), Color32::PLACEHOLDER).size().x;
        });
        assert!(cut.0.ends_with('…') && cut.0.chars().count() > 5, "длинное имя не обрезано: {}", cut.0);
        assert!(cut.3 <= 120.0, "обрезка шире бюджета: {}", cut.3);
        assert_eq!(cut.1, "Коротко");
        assert_eq!(cut.2, LONG, "тесный бюджет испортил текст");
    }

    /// Обрезка середины: длинный хост влезает в бюджет с «…» в середине — видны оба края, короткий
    /// не меняется, а тесный бюджет оставляет строку целиком.
    #[test]
    fn a_long_host_is_cut_in_the_middle_to_the_width_budget() {
        let ctx = context();
        const HOST: &str = "portal.example-very-long-subdomain.example.com";
        let font = FontId::proportional(14.0);
        let mut cut = (String::new(), String::new(), String::new(), 0.0_f32, 0.0_f32);
        run(&ctx, vec![], |ui| {
            cut.0 = fit_to_width_middle(ui, HOST, font.clone(), 170.0);
            cut.1 = fit_to_width_middle(ui, "example.com", font.clone(), 170.0);
            cut.2 = fit_to_width_middle(ui, HOST, font.clone(), 10.0);
            cut.3 = ui.painter().layout_no_wrap(cut.0.clone(), font.clone(), Color32::PLACEHOLDER).size().x;
            cut.4 = ui.painter().layout_no_wrap(HOST.to_string(), font.clone(), Color32::PLACEHOLDER).size().x;
        });
        assert!(cut.4 > 170.0, "хост короче бюджета: {}", cut.4);
        assert!(cut.0.contains('…'), "середина не обрезана: {}", cut.0);
        assert!(cut.0.starts_with("portal."), "потеряно начало: {}", cut.0);
        assert!(cut.0.ends_with("example.com"), "потерян конец: {}", cut.0);
        assert!(cut.3 <= 170.0, "обрезка шире бюджета: {}", cut.3);
        assert_eq!(cut.1, "example.com");
        assert_eq!(cut.2, HOST, "тесный бюджет испортил текст");
    }

    /// Две строки: имя сверху и в бюджет ширины площади, статус и моно — второй строкой; моно прижат
    /// к правому краю и не шире 150.
    #[test]
    fn the_two_lines_put_the_status_and_the_mono_under_the_name() {
        let ctx = context();
        let p = palette();
        let area = Rect::from_min_size(Pos2::new(20.0, 40.0), Vec2::new(300.0, 65.0));
        let long_name = "Очень длинное имя браузера, которое не влезает в ширину строки";
        let long_mono = "мс-88-и-ещё-очень-длинный-хвост-метки-который-не-влезает";
        let mut name_rect = Rect::NOTHING;
        let output = run(&ctx, vec![], |ui| {
            name_rect = two_line_text(
                ui,
                &p,
                area,
                long_name,
                FontId::proportional(14.0),
                p.text,
                &[("Личный".to_string(), p.success)],
                Some(long_mono),
            );
        });
        assert!(area.expand(0.01).contains_rect(name_rect), "имя {name_rect:?} шире площади {area:?}");
        let texts: Vec<(String, Pos2, Vec2)> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(text) => Some((text.galley.text().to_string(), text.pos, text.galley.size())),
                _ => None,
            })
            .collect();
        let (name_text, name_pos, _) =
            texts.iter().find(|(text, _, _)| text.starts_with("Очень длинное имя")).expect("имя не нарисовано");
        assert!(name_text.ends_with('…'), "длинное имя без многоточия: {name_text}");
        let (mono_text, mono_pos, mono_size) =
            texts.iter().find(|(text, _, _)| text.contains("мс-88")).expect("моно не нарисовано");
        assert!(mono_text.ends_with('…'), "длинный монохвост без многоточия: {mono_text}");
        assert!(mono_size.x <= 150.5, "монохвост шире 150: {}", mono_size.x);
        assert!((mono_pos.x + mono_size.x - area.right()).abs() <= 1.0, "монохвост не прижат справа: {mono_pos:?}");
        assert!(mono_pos.y > name_pos.y, "моно не во второй строке");
        assert!(texts.iter().any(|(text, _, _)| text == "Личный"), "статус не нарисован");
    }
}
