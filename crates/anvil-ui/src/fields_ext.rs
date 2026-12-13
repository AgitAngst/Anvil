//! Расширения полей: поиск с очисткой и карточка-переключатель.
//!
//! Дополняют [`crate::widgets`], не заменяя их: [`crate::widgets::search_field`]
//! остаётся полем без кнопки очистки, а [`crate::widgets::switch`] — строкой
//! «подпись слева, тумблер справа». Здесь — поле поиска со стабильным id,
//! кнопкой очистки и подсказкой клавиш на пустом тексте, карточка на всю
//! ширину с тумблером в правом верхнем углу и кликом по всей поверхности,
//! а также пиктограмма закладки и плитка с нею. Всё рисуется из
//! [`Palette`], поэтому следует за темой, акцентом, подменённой палитрой
//! (в том числе высоким контрастом) и масштабом egui само.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontId, Key, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2,
};

use crate::icons::{self, Icon};
use crate::surfaces_ext::surface_border;
use crate::theme::{Palette, radius};
use crate::widgets;

/// Активация кастомной кнопки с клавиатуры: Enter/Space при фокусе.
fn keyboard_activated(ui: &Ui, resp: &egui::Response) -> bool {
    resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space))
}

/// Поле поиска со стабильным `id`, подсказкой и очисткой.
///
/// Лупа слева, рамка `field` (в фокусе — акцент программы). Пустое поле
/// показывает справа клавиши вызова (`shortcut`, например `"Ctrl+F"` —
/// чипы идут в визуальном порядке «Ctrl», «F»), непустое — кнопку очистки:
/// крестик 22 px, глиф 14, подсказка она же имя для диктора (`clear_label`).
/// Очистка (клик или Enter/Space на сфокусированной кнопке) опустошает
/// `value` и возвращает `true` вторым значением; вызывающий может тем же
/// кадром вернуть полю фокус по `id`. Возвращаемый ответ — ответ текстового
/// поля, как у [`crate::widgets::search_field`].
pub fn search_field_with_clear(
    ui: &mut Ui,
    id: egui::Id,
    value: &mut String,
    hint: &str,
    clear_label: &str,
    shortcut: Option<&str>,
) -> (egui::Response, bool) {
    let p = Palette::of(ui);
    let focused = ui.memory(|m| m.has_focus(id));
    let border = if focused { p.accent } else { p.border };
    let total_w = ui.available_width();
    let mut cleared = false;
    let response = egui::Frame::new()
        .fill(p.field)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(radius::CONTROL)
        .inner_margin(Margin { left: 8, right: 6, top: 0, bottom: 0 })
        .show(ui, |ui| {
            ui.set_width((total_w - 16.0).max(40.0));
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                icons::paint(ui.painter(), rect, Icon::Search, p.faint);
                let reserve = if value.is_empty() { if shortcut.is_some() { 64.0 } else { 0.0 } } else { 26.0 };
                let edit = egui::TextEdit::singleline(value)
                    .id(id)
                    .margin(Margin::ZERO)
                    .font(FontId::proportional(14.0))
                    .hint_text(RichText::new(hint).color(p.faint))
                    .frame(egui::Frame::NONE)
                    .desired_width((ui.available_width() - reserve).max(40.0));
                let r = ui.add(edit);
                if value.is_empty() {
                    if let Some(keys) = shortcut {
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for key in keys.split('+').rev() {
                                let _ = widgets::kbd(ui, key);
                            }
                        });
                    }
                } else {
                    // Маленькая кнопка очистки в той же строке поля (22 px,
                    // высота поля от текста не растёт).
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
                    let color = if resp.hovered() { p.text } else { p.weak };
                    icons::paint(
                        ui.painter(),
                        Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
                        Icon::Close,
                        color,
                    );
                    widgets::focus_ring(ui, rect, &resp, radius::CONTROL);
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(clear_label.to_string());
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, clear_label.to_string())
                    });
                    if resp.clicked() || keyboard_activated(ui, &resp) {
                        cleared = true;
                        value.clear();
                    }
                }
                r
            })
            .inner
        })
        .inner;
    (response, cleared)
}

/// Контур ленты-закладки по центру в заданном размере: пиктограмма своими
/// линиями, как значки набора, толщиной 2 px.
pub fn paint_bookmark(painter: &egui::Painter, centre: Pos2, size: f32, color: Color32) {
    let w = size * 0.62;
    let h = size;
    let x0 = centre.x - w / 2.0;
    let y0 = centre.y - h / 2.0;
    let pts = vec![
        egui::pos2(x0, y0),
        egui::pos2(x0 + w, y0),
        egui::pos2(x0 + w, y0 + h),
        egui::pos2(centre.x, y0 + h * 0.72),
        egui::pos2(x0, y0 + h),
    ];
    painter.add(egui::Shape::closed_line(pts, Stroke::new(2.0, color)));
}

/// Плитка закладки: мягкая акцентная подложка радиуса карточки и контур
/// ленты акцентом посередине (глиф — половина стороны). Возвращает rect
/// плитки; место выделяет сама, как прочие плитки набора.
pub fn bookmark_tile(ui: &mut Ui, size: f32) -> Rect {
    let p = Palette::of(ui);
    let (tile, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter().rect_filled(tile, CornerRadius::same(radius::CARD), p.soft(p.accent));
    paint_bookmark(ui.painter(), tile.center(), size / 2.0, p.accent_text);
    tile
}

/// Пилюля-переключатель в заданном rect (обычно 38×20): дорожка акцентом во
/// включённом состоянии и `border_strong` в выключенном, ручка кругом у
/// края. В высоком контрасте дорожка и ручка совпадали бы по цвету
/// (`border_strong == text`) — выключенная ручка берёт фон окна, иначе
/// пилюля читалась бы сплошной.
pub fn paint_switch_pill(painter: &egui::Painter, rect: Rect, on: bool, p: &Palette) {
    let knob_r = (rect.height() / 2.0 - 3.0).max(1.0);
    painter.rect_filled(
        rect,
        CornerRadius::same((rect.height() / 2.0) as u8),
        if on { p.accent } else { p.border_strong },
    );
    let knob_x = if on { rect.right() - knob_r } else { rect.left() + knob_r };
    let knob = if on {
        p.on_accent
    } else if p.border_strong == p.text {
        p.bg
    } else {
        p.card
    };
    painter.circle_filled(egui::pos2(knob_x, rect.center().y), knob_r, knob);
}

/// Карточка-переключатель на всю доступную ширину: спокойная поверхность
/// `card` с кромкой [`surface_border`], радиус карточки, поля 12. Содержимое
/// (`content`: плитка, тексты, превью,
/// предупреждение — что нужно вызывающему) занимает строку слева, пилюля
/// 38×20 стоит у правого верхнего угла.
///
/// Клик по всей поверхности карточки — а также Enter/Space при фокусе —
/// переключает `on` и возвращает `true`. Имя для диктора — `label`,
/// состояние сообщается как у чекбокса; у сфокусированной карточки рисуется
/// рамка фокуса набора. `id` должен быть стабильным и своим у каждой
/// карточки на экране.
pub fn switch_card(ui: &mut Ui, id: egui::Id, on: &mut bool, label: &str, content: impl FnOnce(&mut Ui)) -> bool {
    let p = Palette::of(ui);
    let edge = surface_border(&p);
    let frame_resp = egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(CornerRadius::same(radius::CARD))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                content(ui);
                // Пилюля у верха строки: содержимое под нею (предупреждение)
                // не должно сдвигать её вниз.
                ui.with_layout(egui::Layout::right_to_left(Align::Min), |ui| {
                    let (track, _) = ui.allocate_exact_size(Vec2::new(38.0, 20.0), Sense::hover());
                    paint_switch_pill(ui.painter(), track, *on, &p);
                });
            });
        });
    let mut resp = ui.interact(frame_resp.response.rect, id, Sense::click());
    let enabled = ui.is_enabled();
    let toggled = enabled && (resp.clicked() || keyboard_activated(ui, &resp));
    if toggled {
        *on = !*on;
        resp.mark_changed();
    }
    widgets::focus_ring(ui, frame_resp.response.rect, &resp, radius::CARD);
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, label.to_string()));
    toggled
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Accent, ThemeChoice};
    use eframe::egui::accesskit::{Role, Toggled};
    use eframe::egui::{Context, Event, FullOutput, Id, Key, Modifiers, PointerButton, RawInput, Response, Shape};

    const SCREEN: Vec2 = Vec2::new(460.0, 320.0);
    const HINT: &str = "Поиск по браузерам";
    const CLEAR: &str = "Очистить";
    const CARD: &str = "Запоминать выбор";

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

    fn key(key: Key) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    /// Что диктор получил в этом кадре: роль, имя, состояние, место.
    #[derive(Debug, Clone)]
    struct Spoken {
        role: Role,
        label: String,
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

    /// Нарисованный текст `text`: где он и каким начертанием.
    fn painted(out: &FullOutput, text: &str) -> Vec<(Pos2, Vec2, FontId, Color32)> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Text(t) if t.galley.text() == text => {
                    let format = &t.galley.job.sections[0].format;
                    Some((t.pos, t.galley.size(), format.font_id.clone(), format.color))
                }
                _ => None,
            })
            .collect()
    }

    // ─── Поиск с очисткой ───────────────────────────────────────────────────

    fn search(ctx: &Context, value: &mut String, events: Vec<Event>) -> (Response, bool, FullOutput) {
        let mut response = None;
        let mut cleared = false;
        let out = frame(ctx, events, |ui| {
            ui.add_space(8.0);
            let (r, c) = search_field_with_clear(ui, Id::new("search-test"), value, HINT, CLEAR, Some("Ctrl+F"));
            response = Some(r);
            cleared = c;
        });
        (response.expect("поле поиска нарисовано"), cleared, out)
    }

    /// Нарисованная рамка поля (`field`).
    fn field_rect(out: &FullOutput, p: &Palette) -> Rect {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(r) if r.fill == p.field => Some(r.rect),
                _ => None,
            })
            .next()
            .expect("рамка поля не нарисована")
    }

    /// Пустое поле поиска: подсказка и клавиши вызова справа, кнопки очистки нет и очистка не объявлена.
    #[test]
    fn an_empty_search_shows_the_hint_and_the_keys_instead_of_the_clear_button() {
        for theme in [ThemeChoice::Dark, ThemeChoice::Light] {
            let ctx = context(theme);
            let p = Palette::of_ctx(&ctx);
            let mut value = String::new();
            let (_, cleared, out) = search(&ctx, &mut value, vec![]);
            assert!(!cleared, "{theme:?}: пустое поле объявило очистку");
            assert_eq!(painted(&out, HINT).len(), 1, "{theme:?}: пустое поле без подсказки");
            assert!(spoken(&out).iter().all(|s| s.label != CLEAR), "{theme:?}: пустое поле показывает кнопку очистки");
            let field = field_rect(&out, &p);
            for chip in ["Ctrl", "F"] {
                let chips = painted(&out, chip);
                assert_eq!(chips.len(), 1, "{theme:?}: нет чипа «{chip}»");
                let chip_rect = Rect::from_min_size(chips[0].0, chips[0].1);
                assert!(
                    chip_rect.right() <= field.right() + 0.5,
                    "{theme:?}: чип «{chip}» {chip_rect:?} вылез из поля"
                );
                assert!(
                    (field.center().y - chip_rect.center().y).abs() < 6.0,
                    "{theme:?}: чип «{chip}» {chip_rect:?} не по центру поля"
                );
                assert!(chip_rect.left() > field.center().x, "{theme:?}: чип «{chip}» не у правого края поля");
            }
        }
    }

    /// Непустой текст: клавиши уходят, «×» 22 px стоит в поле у правого края, клик очищает и говорит об этом.
    #[test]
    fn the_clear_button_empties_the_search_and_returns_the_flag() {
        for theme in [ThemeChoice::Dark, ThemeChoice::Light] {
            let ctx = context(theme);
            let p = Palette::of_ctx(&ctx);
            let mut value = "chrom".to_owned();
            let (_, cleared, out) = search(&ctx, &mut value, vec![]);
            assert!(!cleared, "{theme:?}: очистка объявлена без нажатия");
            assert!(painted(&out, "Ctrl").is_empty(), "{theme:?}: клавиши вызова остались при набранном тексте");
            assert!(painted(&out, HINT).is_empty(), "{theme:?}: подсказка осталась при набранном тексте");
            let field = field_rect(&out, &p);
            let seen = spoken(&out);
            let button = heard(&seen, CLEAR).clone();
            assert_eq!(button.role, Role::Button, "{theme:?}: «×» диктору не кнопка");
            assert!(
                (button.rect.width() - 22.0).abs() < 0.01 && (button.rect.height() - 22.0).abs() < 0.01,
                "{theme:?}: «×» не 22×22: {:?}",
                button.rect
            );
            assert!(
                (field.center().y - button.rect.center().y).abs() < 6.0,
                "{theme:?}: «×» {:?} не по центру поля {field:?}",
                button.rect
            );
            assert!(
                (field.right() - button.rect.right()).abs() < 8.0,
                "{theme:?}: «×» не у правого края поля: {field:?} и {:?}",
                button.rect
            );
            let mut cleared = false;
            for events in click(button.rect.center()) {
                cleared |= search(&ctx, &mut value, events).1;
            }
            assert!(cleared, "{theme:?}: клик по «×» не сообщил очистку наружу");
            assert!(value.is_empty(), "{theme:?}: текст не очищен: «{value}»");
            let (_, _, after) = search(&ctx, &mut value, vec![]);
            assert_eq!(painted(&after, "Ctrl").len(), 1, "{theme:?}: после очистки не вернулись клавиши вызова");
            assert_eq!(painted(&after, HINT).len(), 1, "{theme:?}: после очистки не вернулась подсказка");
        }
    }

    // ─── Карточка-переключатель ─────────────────────────────────────────────

    fn card(ctx: &Context, id: &str, on: &mut bool, enabled: bool, events: Vec<Event>) -> (bool, FullOutput) {
        let mut toggled = false;
        let out = frame(ctx, events, |ui| {
            ui.add_space(8.0);
            ui.add_enabled_ui(enabled, |ui| {
                toggled = switch_card(ui, Id::new(id), on, CARD, |ui| {
                    ui.label("Хост: a.example");
                });
            });
        });
        (toggled, out)
    }

    /// Нарисованная поверхность карточки (`card` с кромкой).
    fn card_rect(out: &FullOutput, p: &Palette) -> Rect {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(r) if r.fill == p.card && r.stroke.width > 0.0 => Some(r.rect),
                _ => None,
            })
            .next()
            .expect("карточка не нарисована")
    }

    /// Нарисованная дорожка пилюли переключателя (38×20).
    fn pill_track(out: &FullOutput) -> Rect {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(r) if (r.rect.width() - 38.0).abs() < 0.01 && (r.rect.height() - 20.0).abs() < 0.01 => {
                    Some(r.rect)
                }
                _ => None,
            })
            .next()
            .expect("пилюля карточки не нарисована")
    }

    /// Клик по любой части карточки переключает её; пилюля стоит у правого верха, содержимое — слева;
    /// диктор слышит имя и состояние чекбокса.
    #[test]
    fn the_switch_card_flips_on_a_click_anywhere_on_it() {
        let ctx = context(ThemeChoice::Dark);
        let p = Palette::of_ctx(&ctx);
        let mut on = false;
        let (toggled, out) = card(&ctx, "remember", &mut on, true, vec![]);
        assert!(!toggled, "карточка переключилась без нажатия");
        let rect = card_rect(&out, &p);
        let track = pill_track(&out);
        assert!(
            (rect.right() - track.right() - 13.0).abs() < 1.5,
            "пилюля {track:?} не у правого края карточки {rect:?}"
        );
        assert!((track.top() - rect.top() - 13.0).abs() < 1.5, "пилюля {track:?} не у верха карточки {rect:?}");
        let content = painted(&out, "Хост: a.example");
        assert_eq!(content.len(), 1, "содержимое карточки не нарисовано");
        assert!(
            (content[0].0.x - (rect.left() + 13.0)).abs() < 1.5,
            "содержимое {content:?} не на левом поле карточки {rect:?}"
        );
        assert_eq!(heard(&spoken(&out), CARD).role, Role::CheckBox, "карточка диктору не переключатель");
        assert_eq!(heard(&spoken(&out), CARD).toggled, Some(false), "диктор слышит включённую карточку");
        let mut toggled = false;
        for events in click(track.center()) {
            toggled |= card(&ctx, "remember", &mut on, true, events).0;
        }
        assert!(toggled, "клик по пилюле не переключил карточку");
        assert!(on, "карточка не включилась кликом по пилюле");
        let out = card(&ctx, "remember", &mut on, true, vec![]).1;
        assert_eq!(heard(&spoken(&out), CARD).toggled, Some(true), "диктор не слышит включённую карточку");
        for events in click(rect.center()) {
            card(&ctx, "remember", &mut on, true, events);
        }
        assert!(!on, "клик по середине карточки не выключил её");
        let out = card(&ctx, "remember", &mut on, true, vec![]).1;
        assert_eq!(heard(&spoken(&out), CARD).toggled, Some(false), "диктор не слышит выключенную карточку");
    }

    /// Сфокусированная карточка переключается Enter/Space, как кнопка, и сообщает о смене.
    #[test]
    fn a_focused_switch_card_toggles_from_the_keyboard() {
        let ctx = context(ThemeChoice::Light);
        let mut on = false;
        card(&ctx, "remember-keys", &mut on, true, vec![]);
        ctx.memory_mut(|m| m.request_focus(Id::new("remember-keys")));
        assert!(card(&ctx, "remember-keys", &mut on, true, vec![key(Key::Space)]).0, "Space не переключил");
        assert!(on, "Space не включил сфокусированную карточку");
        assert!(card(&ctx, "remember-keys", &mut on, true, vec![key(Key::Enter)]).0, "Enter не переключил");
        assert!(!on, "Enter не выключил сфокусированную карточку");
    }

    /// Выключенная карточка молчит на клик и говорит диктору, что выключена.
    #[test]
    fn a_disabled_switch_card_does_not_toggle() {
        let ctx = context(ThemeChoice::Dark);
        let mut on = false;
        let (_, out) = card(&ctx, "remember-off", &mut on, false, vec![]);
        let seen = spoken(&out);
        let node = heard(&seen, CARD);
        let rect = node.rect;
        assert!(node.disabled, "выключенная карточка не сказала диктору, что выключена");
        assert_eq!(node.toggled, Some(false), "выключенная карточка объявлена включённой");
        for events in click(rect.center()) {
            card(&ctx, "remember-off", &mut on, false, events);
        }
        assert!(!on, "выключенная карточка переключилась кликом");
    }

    /// Пилюля показывает состояние краями: включённая — акцентом и ручкой справа, выключенная — кромкой и ручкой слева.
    #[test]
    fn the_pill_puts_the_knob_on_the_side_of_the_state() {
        let ctx = context(ThemeChoice::Dark);
        let p = Palette::of_ctx(&ctx);
        let on_rect = Rect::from_min_size(Pos2::new(20.0, 20.0), Vec2::new(38.0, 20.0));
        let off_rect = Rect::from_min_size(Pos2::new(20.0, 60.0), Vec2::new(38.0, 20.0));
        let out = frame(&ctx, vec![], |ui| {
            paint_switch_pill(ui.painter(), on_rect, true, &p);
            paint_switch_pill(ui.painter(), off_rect, false, &p);
        });
        let track = |rect: Rect| {
            out.shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Rect(r)
                        if (r.rect.width() - 38.0).abs() < 0.01 && (r.rect.top() - rect.top()).abs() < 0.01 =>
                    {
                        Some(r.fill)
                    }
                    _ => None,
                })
                .next()
                .expect("дорожка пилюли не нарисована")
        };
        let knob = |rect: Rect| {
            out.shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    Shape::Circle(c) if (c.center.y - rect.center().y).abs() < 0.01 => Some((c.center.x, c.fill)),
                    _ => None,
                })
                .next()
                .expect("ручка пилюли не нарисована")
        };
        assert_eq!(track(on_rect), p.accent, "включённая пилюля не акцентом");
        let (on_x, on_fill) = knob(on_rect);
        assert_eq!(on_fill, p.on_accent, "включённая ручка не на акценте");
        assert!(on_x > on_rect.center().x, "включённая ручка не справа");
        assert_eq!(track(off_rect), p.border_strong, "выключенная пилюля не кромкой");
        let (off_x, off_fill) = knob(off_rect);
        assert!(off_x < off_rect.center().x, "выключенная ручка не слева");
        assert_ne!(off_fill, p.border_strong, "выключенная ручка слилась с дорожкой");
    }
}
