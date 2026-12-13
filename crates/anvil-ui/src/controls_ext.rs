//! Дополнительные контролы поверх [`crate::widgets`]: равные вкладки, компактный
//! выбор пилюлей, текстовое действие, поле с ошибкой и строки ошибки/предупреждения.
//! Подписи, зерно id и язык — у вызывающего; размеры, фокус и доступные имена — здесь.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Margin, RichText, Sense, Stroke, TextEdit, Vec2,
};

use crate::icons::{self, Icon};
use crate::theme::{Palette, radius, semibold};
use crate::widgets;

/// Текстовое действие без подложки: главное — semibold, второстепенное — обычным
/// приглушённым текстом; клик по подписи. Выключенное — `faint`, только hover.
pub fn text_action(
    ui: &mut egui::Ui,
    p: &Palette,
    label: &str,
    semibold: bool,
    color: Color32,
    enabled: bool,
) -> egui::Response {
    let font = if semibold { crate::theme::semibold(14.0) } else { FontId::proportional(14.0) };
    let shown = if enabled { color } else { p.faint };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, shown);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(galley.size().x, 24.0), if enabled { Sense::click() } else { Sense::hover() });
    ui.painter().galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, shown);
    if enabled {
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Пилюля значения с шевроном: мягкий акцентный фон, акцентный текст; по щелчку —
/// меню набора с галочкой текущего. Возвращает `true`, если значение изменилось.
pub fn pill_select<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let p = Palette::of(ui);
    let current = options.iter().find(|(v, _)| v == value).map(|(_, l)| *l).unwrap_or("");
    let galley = ui.painter().layout_no_wrap(current.to_string(), semibold(13.0), p.accent_text);
    let width = galley.size().x + 11.0 + 18.0;
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    let fill = if response.hovered() { p.badge_fill(p.accent) } else { p.soft(p.accent) };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    ui.painter().galley(egui::pos2(rect.left() + 11.0, rect.center().y - galley.size().y / 2.0), galley, p.accent_text);
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        "›",
        FontId::proportional(14.0),
        p.accent_text,
    );
    widgets::focus_ring(ui, rect, &response, 8);
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    let entries: Vec<(&str, Option<&str>)> = options.iter().map(|(_, l)| (*l, None)).collect();
    let picked = widgets::menu_fit(&response, 140.0, &entries, |ui| {
        let mut picked = None;
        for (v, l) in options {
            if widgets::menu_check(ui, *value == *v, l).clicked() {
                picked = Some(*v);
            }
        }
        picked
    });
    match picked {
        Some(Some(v)) if v != *value => {
            *value = v;
            true
        }
        _ => false,
    }
}

/// Равные вкладки на всю ширину содержимого: подпись по центру своей области,
/// геометрию не двигает полужирность выбранной — горизонтальный центр считается от
/// фактической ширины глифов, вертикаль — от центра области. Индикатор занимает всю
/// выбранную область — зона кнопки и зона индикатора одни и те же. `seed` — зерно id
/// вкладок у вызывающего (фокус не зависит от языка подписей).
pub fn even_tabs(ui: &mut egui::Ui, p: &Palette, tab: &mut usize, labels: &[&str], seed: &str) {
    let width = ui.available_width();
    let slot_w = width / labels.len().max(1) as f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.border));
    for (i, label) in labels.iter().enumerate() {
        let slot =
            egui::Rect::from_min_size(egui::pos2(rect.left() + slot_w * i as f32, rect.top()), Vec2::new(slot_w, 28.0));
        let resp = ui.interact(slot, ui.make_persistent_id((seed, i)), Sense::click());
        if resp.clicked() {
            *tab = i;
        }
        let selected = *tab == i;
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, selected, *label));
        let mut color = if selected { p.text } else { p.weak };
        if resp.hovered() && !selected {
            color = p.text;
        }
        let font = if selected { semibold(14.0) } else { FontId::proportional(14.0) };
        let galley = ui.painter().layout_no_wrap(label.to_string(), font, color);
        ui.painter().galley(
            egui::pos2(slot.center().x - galley.size().x / 2.0, slot.center().y - galley.size().y / 2.0),
            galley,
            color,
        );
        widgets::focus_ring(ui, slot, &resp, 6);
        resp.on_hover_cursor(CursorIcon::PointingHand);
        if selected {
            let bar = egui::Rect::from_min_max(
                egui::pos2(slot.left(), rect.bottom() - 3.0),
                egui::pos2(slot.right(), rect.bottom()),
            );
            ui.painter().rect_filled(bar, CornerRadius::same(1), p.accent);
        }
    }
}

/// Поле ввода: рамка `field`, в фокусе — акцент, при ошибке — `danger`.
/// `seed` — зерно id поля у вызывающего. Обратно совместимый вид без
/// доступного имени; имя для диктора — [`text_field_named`].
pub fn text_field(
    ui: &mut egui::Ui,
    seed: &str,
    value: &mut String,
    mono: bool,
    error: bool,
    hint: &str,
) -> egui::Response {
    text_field_named(ui, seed, value, mono, error, hint, "")
}

/// То же поле с доступным именем `label` для диктора: к уже созданному узлу
/// доступности поля добавляется только подпись, поэтому роль `TextInput`,
/// значение и правка текста (TextRun и действия egui) остаются прежними.
/// Пустая `label` — как [`text_field`].
pub fn text_field_named(
    ui: &mut egui::Ui,
    seed: &str,
    value: &mut String,
    mono: bool,
    error: bool,
    hint: &str,
    label: &str,
) -> egui::Response {
    let p = Palette::of(ui);
    let id = ui.make_persistent_id(seed);
    let focused = ui.memory(|m| m.has_focus(id));
    let border = if error {
        p.danger
    } else if focused {
        p.accent
    } else {
        p.border
    };
    let mut edit = TextEdit::singleline(value)
        .id(id)
        .margin(Margin::ZERO)
        .frame(egui::Frame::NONE)
        .desired_width(ui.available_width())
        .hint_text(RichText::new(hint.to_string()).color(p.faint));
    if mono {
        edit = edit.font(FontId::monospace(13.0));
    }
    let response = egui::Frame::new()
        .fill(p.field)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(radius::CONTROL)
        .inner_margin(Margin { left: 8, right: 8, top: 3, bottom: 3 })
        .show(ui, |ui| ui.add(edit))
        .inner;
    if !label.is_empty() {
        // Только подпись: роль, значение и правку поля не заменяем.
        response.ctx.accesskit_node_builder(response.id, |node| node.set_label(label.to_owned()));
    }
    response
}

/// Строка поля `color`: значок предупреждения и подпись одним тоном — цвет не
/// единственный носитель смысла.
fn tone_line(ui: &mut egui::Ui, color: Color32, message: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
        icons::paint(ui.painter(), rect, Icon::Warning, color);
        ui.add_space(5.0);
        ui.label(RichText::new(message).size(13.0).color(color));
    });
}

/// Ошибка поля: блокирующая причина красным под полем (поле при этом — [`text_field`] с `error`).
pub fn error_line(ui: &mut egui::Ui, p: &Palette, message: &str) {
    tone_line(ui, p.danger, message);
}

/// Предупреждение поля: неблокирующее замечание тоном warning — сохранение не запрещает.
pub fn warning_line(ui: &mut egui::Ui, p: &Palette, message: &str) {
    tone_line(ui, p.warning, message);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Accent, ThemeChoice};
    use eframe::egui::accesskit::{Role, Toggled};
    use eframe::egui::{
        Context, Event, FontFamily, FullOutput, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Response, Shape, Ui,
    };

    const SCREEN: Vec2 = Vec2::new(460.0, 420.0);
    const TABS: [&str; 3] = ["Общие", "Профили", "Клавиши"];

    fn context(theme: ThemeChoice) -> Context {
        let ctx = Context::default();
        crate::install(&ctx, Accent::BLUE, theme);
        ctx.enable_accesskit();
        ctx
    }

    /// Один кадр окна `SCREEN` с событиями `events`.
    fn frame(ctx: &Context, events: Vec<Event>, mut add: impl FnMut(&mut Ui)) -> FullOutput {
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| add(ui));
        out.textures_delta.clear();
        out
    }

    /// Щелчок левой кнопкой в `pos`: подвести, нажать, отпустить — три кадра.
    fn click(pos: Pos2) -> [Vec<Event>; 3] {
        let button =
            |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        [vec![Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]]
    }

    /// Что диктор получил в этом кадре: роль, имя, значение, состояние, место.
    #[derive(Debug, Clone)]
    struct Spoken {
        role: Role,
        label: String,
        value: Option<String>,
        toggled: Option<bool>,
        disabled: bool,
        rect: Rect,
    }

    fn spoken(out: &FullOutput) -> Vec<Spoken> {
        let Some(tree) = &out.platform_output.accesskit_update else {
            return Vec::new();
        };
        tree.nodes
            .iter()
            .filter_map(|(_, node)| {
                let bounds = node.bounds()?;
                Some(Spoken {
                    role: node.role(),
                    label: node.label().unwrap_or_default().to_owned(),
                    value: node.value().map(str::to_owned),
                    toggled: node.toggled().map(|t| t == Toggled::True),
                    disabled: node.is_disabled(),
                    rect: Rect::from_min_max(
                        Pos2::new(bounds.x0 as f32, bounds.y0 as f32),
                        Pos2::new(bounds.x1 as f32, bounds.y1 as f32),
                    ),
                })
            })
            .collect()
    }

    fn heard<'a>(spoken: &'a [Spoken], label: &str) -> &'a Spoken {
        spoken.iter().find(|s| s.label == label).unwrap_or_else(|| panic!("диктор не назвал «{label}»: {spoken:?}"))
    }

    /// Нарисованный текст: где, каким кеглем глифов, каким начертанием и цветом.
    #[derive(Debug, Clone)]
    struct Painted {
        pos: Pos2,
        size: Vec2,
        color: Color32,
        family: FontFamily,
    }

    fn painted(out: &FullOutput, text: &str) -> Vec<Painted> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(t) if t.galley.text() == text => {
                    let format = &t.galley.job.sections[0].format;
                    Some(Painted {
                        pos: t.pos,
                        size: t.galley.size(),
                        color: format.color,
                        family: format.font_id.family.clone(),
                    })
                }
                _ => None,
            })
            .collect()
    }

    // ─── Текстовое действие ─────────────────────────────────────────────────

    fn action(ctx: &Context, label: &str, semibold: bool, enabled: bool, events: Vec<Event>) -> (Response, FullOutput) {
        let mut response = None;
        let out = frame(ctx, events, |ui| {
            let p = Palette::of(ui);
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                response = Some(text_action(ui, &p, label, semibold, p.text, enabled));
            });
        });
        (response.expect("действие нарисовано"), out)
    }

    /// Ответ — по глифам подписи, не шире: правее подписи нажатия нет, а диктор знает имя и место.
    #[test]
    fn a_text_action_answers_on_its_label_and_nowhere_else() {
        for theme in [ThemeChoice::Dark, ThemeChoice::Light] {
            let ctx = context(theme);
            let (r, out) = action(&ctx, "Забыть выбор", false, true, vec![]);
            assert_eq!(r.rect.height(), 24.0, "{theme:?}: высота текстового действия");
            let glyphs = painted(&out, "Забыть выбор");
            assert_eq!(glyphs.len(), 1, "{theme:?}: подпись нарисована не один раз");
            assert!((glyphs[0].size.x - r.rect.width()).abs() < 0.5, "{theme:?}: зона ответа не по глифам");
            let mut clicked = false;
            for events in click(r.rect.center()) {
                clicked |= action(&ctx, "Забыть выбор", false, true, events).0.clicked();
            }
            assert!(clicked, "{theme:?}: клик по подписи не сработал");
            let aside = r.rect.center() + Vec2::new(r.rect.width() / 2.0 + 10.0, 0.0);
            let mut missed = false;
            for events in click(aside) {
                missed |= action(&ctx, "Забыть выбор", false, true, events).0.clicked();
            }
            assert!(!missed, "{theme:?}: нажатие сработало мимо подписи");
            let spoken = spoken(&out);
            let node = heard(&spoken, "Забыть выбор");
            assert_eq!(node.role, Role::Button, "{theme:?}: диктору не кнопка");
            assert!(!node.disabled, "{theme:?}: живое действие названо выключенным");
            assert!((node.rect.width() - r.rect.width()).abs() < 0.5, "{theme:?}: место для диктора не по подписи");
        }
    }

    /// Полужирный вариант — начертанием набора, обычный — обычным; выключенное действие приглушено и молчит.
    #[test]
    fn a_text_action_keeps_its_weight_and_goes_quiet_when_disabled() {
        let ctx = context(ThemeChoice::Dark);
        let (_, bold) = action(&ctx, "Исправить", true, true, vec![]);
        assert_eq!(
            painted(&bold, "Исправить")[0].family,
            semibold(14.0).family,
            "полужирное действие нарисовано не полужирным"
        );
        let (_, plain) = action(&ctx, "Исправить", false, true, vec![]);
        assert_eq!(
            painted(&plain, "Исправить")[0].family,
            FontFamily::Proportional,
            "обычное действие нарисовано не обычным начертанием"
        );
        let p = Palette::of_ctx(&ctx);
        let (r, quiet) = action(&ctx, "Исправить", false, false, vec![]);
        assert_eq!(painted(&quiet, "Исправить")[0].color, p.faint, "выключенное действие не приглушено");
        let mut clicked = false;
        for events in click(r.rect.center()) {
            clicked |= action(&ctx, "Исправить", false, false, events).0.clicked();
        }
        assert!(!clicked, "выключенное действие нажалось");
    }

    // ─── Вкладки ────────────────────────────────────────────────────────────

    /// Кадр с вкладками: их место (на всю ширину, 28 в высоту) и увиденное диктором.
    fn tabs(ctx: &Context, tab: &mut usize, events: Vec<Event>) -> (Rect, FullOutput) {
        let mut origin = Pos2::ZERO;
        let mut width = 0.0;
        let out = frame(ctx, events, |ui| {
            let p = Palette::of(ui);
            ui.add_space(8.0);
            origin = ui.next_widget_position();
            width = ui.available_width();
            even_tabs(ui, &p, tab, &TABS, "tabs-test");
        });
        (Rect::from_min_size(origin, Vec2::new(width, 28.0)), out)
    }

    /// Вкладки делят ширину поровну: клик выбирает свою треть, а диктор слышит, какая выбрана.
    #[test]
    fn an_even_tab_takes_its_third_and_says_it_is_chosen() {
        let ctx = context(ThemeChoice::Light);
        let mut tab = 0;
        let (rect, _) = tabs(&ctx, &mut tab, vec![]);
        let slot = rect.width() / 3.0;
        for index in [2, 1] {
            let at = Pos2::new(rect.left() + slot * (index as f32 + 0.5), rect.center().y);
            for events in click(at) {
                tabs(&ctx, &mut tab, events);
            }
            assert_eq!(tab, index, "клик по третьей области не выбрал вкладку {index}");
        }
        let out = tabs(&ctx, &mut tab, vec![]).1;
        let spoken = spoken(&out);
        for (index, label) in TABS.iter().enumerate() {
            let node = heard(&spoken, label);
            assert_eq!(node.role, Role::Button, "вкладка «{label}» диктору не кнопка");
            assert_eq!(node.toggled, Some(index == tab), "вкладка «{label}» сообщает не то состояние");
            let left = rect.left() + slot * index as f32;
            assert!((node.rect.left() - left).abs() < 0.5, "область вкладки «{label}» не своя треть");
            assert!((node.rect.width() - slot).abs() < 0.5, "область вкладки «{label}» не на всю треть");
        }
    }

    /// Подписи не съезжают при переключении: центр — от глифов к центру своей трети, индикатор — на всю треть.
    #[test]
    fn tab_labels_keep_their_centres_and_the_indicator_covers_the_whole_slot() {
        let ctx = context(ThemeChoice::Dark);
        let centre = |out: &FullOutput, label: &str| {
            let glyphs = painted(out, label);
            assert_eq!(glyphs.len(), 1, "подпись «{label}» нарисована не один раз");
            glyphs[0].pos.x + glyphs[0].size.x / 2.0
        };
        let mut tab = 0;
        let (rect, first) = tabs(&ctx, &mut tab, vec![]);
        let slot = rect.width() / 3.0;
        let before: Vec<f32> = TABS.iter().map(|label| centre(&first, label)).collect();
        tab = 2;
        let (_, second) = tabs(&ctx, &mut tab, vec![]);
        let after: Vec<f32> = TABS.iter().map(|label| centre(&second, label)).collect();
        for (index, label) in TABS.iter().enumerate() {
            assert!(
                (before[index] - after[index]).abs() < 0.01,
                "«{label}» сдвинулась при смене выбранной: {} → {}",
                before[index],
                after[index]
            );
            let want = rect.left() + slot * (index as f32 + 0.5);
            assert!(
                (after[index] - want).abs() < 1.0,
                "«{label}» не по центру своей трети: {} вместо {want}",
                after[index]
            );
        }
        let p = Palette::of_ctx(&ctx);
        let bar = second
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(r) if r.fill == p.accent && (r.rect.height() - 3.0).abs() < 0.01 => Some(r.rect),
                _ => None,
            })
            .next()
            .expect("индикатор выбранной вкладки не нарисован");
        let chosen = rect.left() + slot * 2.0;
        assert!(
            (bar.left() - chosen).abs() < 0.5 && (bar.right() - (chosen + slot)).abs() < 0.5,
            "индикатор {bar:?} не на всю выбранную треть"
        );
        assert!((bar.bottom() - rect.bottom()).abs() < 0.5, "индикатор {bar:?} не у нижней кромки вкладок");
    }

    // ─── Поле ввода ─────────────────────────────────────────────────────────

    fn field(
        ctx: &Context,
        seed: &str,
        value: &mut String,
        mono: bool,
        error: bool,
        hint: &str,
        events: Vec<Event>,
    ) -> (Response, Id, FullOutput) {
        let mut response = None;
        let mut id = None;
        let out = frame(ctx, events, |ui| {
            ui.add_space(8.0);
            id = Some(ui.make_persistent_id(seed));
            response = Some(text_field(ui, seed, value, mono, error, hint));
        });
        (response.expect("поле нарисовано"), id.expect("у поля есть id"), out)
    }

    /// Кадр поля с доступным именем «Папка».
    fn named_field(ctx: &Context, seed: &str, value: &mut String, events: Vec<Event>) -> FullOutput {
        frame(ctx, events, |ui| {
            ui.add_space(8.0);
            text_field_named(ui, seed, value, true, false, "", "Папка");
        })
    }

    /// Рамки, нарисованные в кадре: по ним видно, чем поле отвечает на фокус и на ошибку.
    fn frame_strokes(out: &FullOutput) -> Vec<Stroke> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke),
                _ => None,
            })
            .collect()
    }

    /// Спокойное поле — кромкой `field`, в фокусе — акцентом, с ошибкой — danger, и ошибка сильнее фокуса.
    #[test]
    fn a_text_field_shows_focus_and_error_on_its_border() {
        let ctx = context(ThemeChoice::Dark);
        let p = Palette::of_ctx(&ctx);
        let mut value = String::new();
        let (_, id, calm) = field(&ctx, "time", &mut value, false, false, "12:30", vec![]);
        assert_eq!(frame_strokes(&calm), vec![Stroke::new(1.0, p.border)], "спокойное поле без своей кромки");
        let (_, _, wrong) = field(&ctx, "time", &mut value, false, true, "12:30", vec![]);
        assert_eq!(frame_strokes(&wrong), vec![Stroke::new(1.0, p.danger)], "поле с ошибкой без danger-кромки");
        ctx.memory_mut(|m| m.request_focus(id));
        let (_, _, focused) = field(&ctx, "time", &mut value, false, false, "12:30", vec![]);
        assert_eq!(frame_strokes(&focused), vec![Stroke::new(1.0, p.accent)], "поле в фокусе без акцентной кромки");
        let (_, _, both) = field(&ctx, "time", &mut value, false, true, "12:30", vec![]);
        assert_eq!(frame_strokes(&both), vec![Stroke::new(1.0, p.danger)], "ошибка в фокусе не перекрыла акцент");
    }

    /// Клик ставит курсор, ввод доходит до значения, подсказка уходит; `mono` — моноширинным.
    #[test]
    fn typing_into_a_text_field_replaces_the_hint() {
        let ctx = context(ThemeChoice::Light);
        let mut value = String::new();
        let (r, _, out) = field(&ctx, "time", &mut value, false, false, "12:30", vec![]);
        assert_eq!(painted(&out, "12:30").len(), 1, "пустое поле без подсказки");
        for events in click(r.rect.center()) {
            field(&ctx, "time", &mut value, false, false, "12:30", events);
        }
        field(&ctx, "time", &mut value, false, false, "12:30", vec![Event::Text("8.5".to_owned())]);
        assert_eq!(value, "8.5", "ввод не дошёл до значения");
        let (_, _, typed) = field(&ctx, "time", &mut value, false, false, "12:30", vec![]);
        assert!(painted(&typed, "12:30").is_empty(), "подсказка осталась под набранным текстом");
        let glyphs = painted(&typed, "8.5");
        assert_eq!(glyphs.len(), 1, "набранное значение не нарисовано");
        assert_eq!(glyphs[0].family, FontFamily::Proportional, "обычное поле нарисовано не обычным начертанием");
        let mut mono = value.clone();
        let (_, _, monospaced) = field(&ctx, "rule", &mut mono, true, false, "", vec![]);
        assert_eq!(
            painted(&monospaced, "8.5")[0].family,
            FontFamily::Monospace,
            "поле с `mono` нарисовано не моноширинным"
        );
    }

    /// Поле с доступным именем: диктор слышит подпись «Папка», поле остаётся полем ввода
    /// со своим значением, а набор текста идёт прежним путём правки.
    #[test]
    fn a_named_text_field_keeps_its_value_and_editing() {
        let ctx = context(ThemeChoice::Light);
        let mut value = String::new();
        let out = named_field(&ctx, "folder", &mut value, vec![]);
        let node = heard(&spoken(&out), "Папка").clone();
        assert_eq!(node.role, Role::TextInput, "названное поле диктору не поле ввода");
        assert_eq!(node.value.as_deref(), Some(""), "у названного поля пропало значение");
        for events in click(node.rect.center()) {
            named_field(&ctx, "folder", &mut value, events);
        }
        named_field(&ctx, "folder", &mut value, vec![Event::Text(r"C:\Docs".to_owned())]);
        assert_eq!(value, r"C:\Docs", "ввод в названное поле не дошёл до значения");
        let typed = named_field(&ctx, "folder", &mut value, vec![]);
        let after = spoken(&typed);
        let node = heard(&after, "Папка");
        assert_eq!(node.role, Role::TextInput, "после ввода поле перестало быть полем ввода");
        assert_eq!(node.value.as_deref(), Some(r"C:\Docs"), "набранное значение пропало у диктора");
    }

    // ─── Пилюля-выбор ───────────────────────────────────────────────────────

    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Mode {
        Ask,
        Always,
        Never,
    }

    const MODES: [(Mode, &str); 3] = [(Mode::Ask, "Спрашивать"), (Mode::Always, "Всегда"), (Mode::Never, "Никогда")];

    fn pill(ctx: &Context, value: &mut Mode, events: Vec<Event>) -> (bool, FullOutput) {
        let mut changed = false;
        let out = frame(ctx, events, |ui| {
            ui.add_space(10.0);
            changed = pill_select(ui, value, &MODES);
        });
        (changed, out)
    }

    /// Место пилюли по нарисованной мягкой подложке 28 в высоту.
    fn pill_rect(out: &FullOutput, p: &Palette) -> Rect {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(r) if r.fill == p.soft(p.accent) && (r.rect.height() - 28.0).abs() < 0.01 => Some(r.rect),
                _ => None,
            })
            .next()
            .expect("пилюля не нарисована")
    }

    /// Пилюля мягкая, шеврон справа от подписи, а меню набора ставит галочку и меняет значение.
    #[test]
    fn a_pill_opens_its_menu_and_changes_the_value() {
        let ctx = context(ThemeChoice::Dark);
        let p = Palette::of_ctx(&ctx);
        let mut value = Mode::Ask;
        let (_, out) = pill(&ctx, &mut value, vec![]);
        let rect = pill_rect(&out, &p);
        let glyphs = painted(&out, "Спрашивать");
        assert_eq!(glyphs.len(), 1);
        assert!((glyphs[0].pos.x - (rect.left() + 11.0)).abs() < 0.5, "подпись не в отступе пилюли");
        let chevron = painted(&out, "›");
        assert_eq!(chevron.len(), 1, "у пилюли нет шеврона");
        assert!((chevron[0].pos.x + chevron[0].size.x - (rect.right() - 8.0)).abs() < 0.5, "шеврон не у правого края");
        for events in click(rect.center()) {
            pill(&ctx, &mut value, events);
        }
        for _ in 0..3 {
            pill(&ctx, &mut value, vec![]);
        }
        let out = pill(&ctx, &mut value, vec![]).1;
        let spoken = spoken(&out);
        let current = heard(&spoken, "Спрашивать");
        assert_eq!(current.role, Role::RadioButton, "пункт меню диктору не выбор");
        assert_eq!(current.toggled, Some(true), "у текущего пункта нет галочки");
        let other = heard(&spoken, "Всегда").clone();
        assert_eq!(other.toggled, Some(false), "у невыбранного пункта есть галочка");
        let mut changed = false;
        for events in click(other.rect.center()) {
            changed |= pill(&ctx, &mut value, events).0;
        }
        assert_eq!(value, Mode::Always, "выбор пункта меню не сменил значение");
        assert!(changed, "смена значения не сообщена наружу");
    }
}
