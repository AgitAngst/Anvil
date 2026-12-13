//! Подсказки клавиш, закреплённая панель справки и многострочные сообщения.
//!
//! Три обобщённых компонента поверх существующих примитивов набора
//! ([`widgets::kbd`], [`widgets::focus_ring`], [`widgets::mono`]):
//!
//! - [`key_hints_row`] — одна строка подсказок слева и произвольный правый
//!   слот (кнопка справки, текст, счётчик) у правого края;
//! - [`help_panel`] — накладная панель списка сочетаний у правого нижнего
//!   края: шапка с крестиком и примечание закреплены, прокручивается только
//!   список; высота панели ограничена местом, которое вызывающий оставляет
//!   под ней (строка подсказок), фокус по крестику и пунктам ведёт вызывающий
//!   через [`help_focus_id`]/[`help_close_id`]/[`help_item_id`];
//! - [`message_block`] — блок предупреждения или ошибки: мягкая подложка
//!   тона, заголовок с иконкой, многострочный моноширинный текст и действия
//!   справа; высоту окна под длинный текст считает [`message_block_height`].
//!
//! Геометрия — та же, что у одноимённых мест программ: строка подсказок
//! отступом 8 сверху, группы через «·», клавиши чипами [`widgets::kbd`]
//! с зазором 2, подписи 12,5 `weak`; панель — поля 12, строки 22 через 2,
//! колонка клавиш под самый широкий набор, описания на одном x;
//! блок сообщения — поля 12, радиус карточки, действия у правого края.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Rect, Response, RichText,
    Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::icons::{self, Icon};
use crate::theme::{Palette, radius, semibold};
use crate::widgets::{self, Tone};

/// Одна подсказка: клавиши (`&["Ctrl", "K"]`, `&["↑", "↓"]`, `&["Enter"]`)
/// и что они делают. Тексты — вызывающего (набор переводов программы).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyHint<'a> {
    /// Клавиши группы слева направо; соседние расходятся на 2.
    pub keys: &'a [&'a str],
    /// Подпись действия справа от клавиш.
    pub label: &'a str,
}

/// Активация с клавиатуры: Enter/Space при фокусе на элементе.
fn keyboard_activated(ui: &Ui, resp: &Response) -> bool {
    resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space))
}

/// Строка подсказок клавиш: слева группы «клавиши + подпись», между
/// группами — «·» цвета `faint` с полями 8, справа — правый слот
/// вызывающего (`right`: обычно кнопка) у правого края на той же строке.
/// Возвращает ответ строки и результат правого слота. Строка не переносится
/// и не режется: вызывающий отвечает за то, что подписи помещаются.
pub fn key_hints_row<R>(ui: &mut Ui, hints: &[KeyHint<'_>], right: impl FnOnce(&mut Ui) -> R) -> (Response, R) {
    let p = Palette::of(ui);
    ui.add_space(8.0);
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (i, hint) in hints.iter().enumerate() {
            if i > 0 {
                ui.add_space(8.0);
                ui.label(RichText::new("·").size(12.5).color(p.faint));
                ui.add_space(8.0);
            }
            for (k, key) in hint.keys.iter().enumerate() {
                if k > 0 {
                    ui.add_space(2.0);
                }
                let _ = widgets::kbd(ui, key);
            }
            ui.add_space(5.0);
            ui.label(RichText::new(hint.label).font(FontId::proportional(12.5)).color(p.weak));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), right)
    });
    // `horizontal` возвращает `InnerResponse<InnerResponse<R>>`: правый слот — вложенный результат.
    (row.response, row.inner.inner)
}

// ─── Панель справки ─────────────────────────────────────────────────────────

/// Внутреннее поле панели справки.
pub const HELP_PAD: f32 = 12.0;
/// Высота закреплённой шапки панели (заголовок и крестик).
pub const HELP_HEADER_H: f32 = 24.0;
/// Зазор между шапкой и списком, а также между списком и примечанием — у
/// примечания свой зазор [`HELP_NOTE_GAP`].
pub const HELP_GAP: f32 = 8.0;
/// Высота строки сочетания в списке (клавиши слева, описание справа).
pub const HELP_ROW_H: f32 = 22.0;
/// Зазор между строками списка.
pub const HELP_ROW_GAP: f32 = 2.0;
/// Зазор между списком и закреплённым примечанием внизу.
pub const HELP_NOTE_GAP: f32 = 4.0;
/// Высота закреплённого примечания внизу панели.
pub const HELP_NOTE_H: f32 = 16.0;

/// Id крестика панели справки в пространстве `salt` вызывающего.
pub fn help_close_id(salt: &str) -> Id {
    Id::new((salt, "close"))
}

/// Id `index`-го пункта списка справки (с нуля) в пространстве `salt`.
pub fn help_item_id(salt: &str, index: usize) -> Id {
    Id::new((salt, "item", index))
}

/// Id фокуса панели: 0 — крестик, `1..=rows` — пункты списка по порядку.
/// Фокус по панели (Tab, стрелки, Home/End, PageUp/PageDown) ведёт
/// вызывающий: компонент только рисует и сообщает закрытия.
pub fn help_focus_id(salt: &str, index: usize) -> Id {
    if index == 0 { help_close_id(salt) } else { help_item_id(salt, index - 1) }
}

/// Высота панели и оставшаяся высота прокручиваемого списка при высоте
/// окна `window_h` и числе строк `rows`: панель не выше места над
/// `reserved_bottom_h` (строка подсказок внизу окна с её полями 12 и 8),
/// шапка и примечание фиксированы, прокручивается только список.
/// Пол панели 96: даже на минимальном окне шапка остаётся в окне.
pub fn help_layout(window_h: f32, rows: usize, reserved_bottom_h: f32) -> (f32, f32) {
    let rows_h = rows as f32 * HELP_ROW_H + rows.saturating_sub(1) as f32 * HELP_ROW_GAP;
    let needed = HELP_PAD * 2.0 + HELP_HEADER_H + HELP_GAP + rows_h + HELP_NOTE_GAP + HELP_NOTE_H;
    let max_h = (window_h - reserved_bottom_h - 12.0 - 8.0).max(96.0);
    let panel_h = needed.min(max_h);
    let list_h = (panel_h - HELP_PAD * 2.0 - HELP_HEADER_H - HELP_GAP - HELP_NOTE_GAP - HELP_NOTE_H).max(0.0);
    (panel_h, list_h)
}

/// Параметры [`help_panel`]. Все тексты — вызывающего, уже переведённые;
/// `id_salt` — пространство id панели (крестик, пункты, подложка, слой),
/// чтобы несколько панелей в окне не делили фокус и прокрутку.
pub struct HelpPanel<'a> {
    /// Заголовок шапки («Клавиши»).
    pub title: &'a str,
    /// Имя и подсказка крестика («Закрыть помощь»).
    pub close_label: &'a str,
    /// Закреплённое примечание внизу («Esc — закрыть помощь»).
    pub note: &'a str,
    /// Пункты списка: клавиши и описание.
    pub items: &'a [KeyHint<'a>],
    /// Область подложки: клик по ней закрывает панель.
    pub content: Rect,
    /// Выбранный фокус: 0 — крестик, `1..=items.len()` — пункты по порядку.
    pub focus: usize,
    /// Прокрутить список к пункту фокуса в этом кадре (вызывающий ставит
    /// после хода фокуса клавишами и сбрасывает после показа).
    pub scroll_focus: bool,
    /// Высота, которую панель не занимает внизу окна (строка подсказок):
    /// панель кладётся над ней, а не перекрывает её.
    pub reserved_bottom_h: f32,
    /// Соль id панели.
    pub id_salt: &'a str,
}

/// Панель справки: подложка блокирует окно под панелью, панель —
/// спокойная поверхность `popup` с тенью у правого нижнего края над
/// зарезервированной зоной [`HelpPanel::reserved_bottom_h`]. Шапка с
/// крестиком и примечание закреплены, прокручивается только список;
/// колонка клавиш — общая под самый широкий набор, описания начинаются
/// на одном x и режутся многоточием по доступной ширине (полное имя —
/// доступная подпись пункта). Возвращает `true`, если панель закрыли
/// в этом кадре (крестик или клик по подложке).
pub fn help_panel(ui: &mut Ui, panel: &HelpPanel<'_>) -> bool {
    let p = Palette::of(ui);
    let items = panel.items;
    let window_h = ui.ctx().input(|i| i.viewport_rect().height());
    let (panel_h, list_h) = help_layout(window_h, items.len(), panel.reserved_bottom_h);
    let panel_w = 300.0_f32.min((panel.content.width() - 28.0).max(220.0));
    let dim = if p.dark { Color32::from_black_alpha(120) } else { Color32::from_black_alpha(50) };
    ui.painter().rect_filled(panel.content, CornerRadius::ZERO, dim);
    let backdrop = ui.interact(panel.content, Id::new((panel.id_salt, "backdrop")), Sense::CLICK);
    let mut closed = backdrop.clicked();
    let mut close_clicked = false;
    // Панель — отдельный слой у правого нижнего края над зарезервированной
    // зоной: обычный scope в строке подсказок начинался бы от курсора.
    egui::Area::new(Id::new((panel.id_salt, "area")))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-14.0, -(panel.reserved_bottom_h + 12.0)))
        .show(ui.ctx(), |ui| {
            // Хитбокс — фактическая панель (та же panel_h), а не запас
            // выше/ниже: клик по фону не должен уходить в подложку.
            let block = Rect::from_min_size(ui.cursor().min, Vec2::new(panel_w, panel_h));
            let _ = ui.interact(block, Id::new((panel.id_salt, "block")), Sense::CLICK);
            egui::Frame::new()
                .fill(p.popup)
                .stroke(Stroke::new(1.0, p.border_strong))
                .corner_radius(radius::CARD)
                .shadow(p.popup_shadow())
                .inner_margin(Margin::same(HELP_PAD as i8))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.set_width(panel_w - HELP_PAD * 2.0);
                    ui.set_height((panel_h - HELP_PAD * 2.0).max(0.0));
                    // Фиксированная шапка высотой `HELP_HEADER_H` с закрытием: выше шапки
                    // панель не растёт, даже если подпись получит строку выше кнопки.
                    let _ = ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), HELP_HEADER_H),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.label(RichText::new(panel.title).font(semibold(14.0)).color(p.text));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (close_rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
                                let resp = ui.interact(close_rect, help_close_id(panel.id_salt), Sense::click());
                                let active = resp.hovered() || resp.has_focus();
                                let color = if active { p.text } else { p.weak };
                                if active {
                                    ui.painter().rect_filled(close_rect, CornerRadius::same(radius::CONTROL), p.hover);
                                }
                                icons::paint(
                                    ui.painter(),
                                    Rect::from_center_size(close_rect.center(), Vec2::splat(14.0)),
                                    Icon::Close,
                                    color,
                                );
                                widgets::focus_ring(ui, close_rect, &resp, radius::CONTROL);
                                let resp =
                                    resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(panel.close_label);
                                close_clicked = resp.clicked() || keyboard_activated(ui, &resp);
                                resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, panel.close_label));
                            });
                        },
                    );
                    ui.add_space(HELP_GAP);
                    // Общая колонка клавиш под самый широкий набор:
                    // описания начинаются на одном x.
                    let keys_width = items
                        .iter()
                        .map(|hint| {
                            let mut width = 0.0;
                            for (i, key) in hint.keys.iter().enumerate() {
                                if i > 0 {
                                    width += 4.0;
                                }
                                width += ui
                                    .painter()
                                    .layout_no_wrap((*key).to_string(), FontId::monospace(11.5), p.weak)
                                    .size()
                                    .x
                                    + 10.0;
                            }
                            width
                        })
                        .fold(0.0, f32::max);
                    let rows_h = items.len() as f32 * HELP_ROW_H + items.len().saturating_sub(1) as f32 * HELP_ROW_GAP;
                    let focus = panel.focus;
                    let scroll_focus = panel.scroll_focus;
                    let focus_offset = if scroll_focus && focus > 0 && list_h > 0.0 {
                        let top = (focus - 1) as f32 * (HELP_ROW_H + HELP_ROW_GAP);
                        (top - (list_h - HELP_ROW_H) / 2.0).clamp(0.0, (rows_h - list_h).max(0.0))
                    } else {
                        0.0
                    };
                    let mut scroll = egui::ScrollArea::vertical()
                        .id_salt((panel.id_salt, "list"))
                        .max_height(list_h)
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, false]);
                    if scroll_focus && focus > 0 {
                        scroll = scroll.vertical_scroll_offset(focus_offset);
                    }
                    scroll.show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.set_width(ui.available_width());
                        for (i, hint) in items.iter().enumerate() {
                            let (row_rect, _) =
                                ui.allocate_exact_size(Vec2::new(ui.available_width(), HELP_ROW_H), Sense::hover());
                            let resp = ui.interact(
                                row_rect,
                                help_item_id(panel.id_salt, i),
                                Sense::focusable_noninteractive(),
                            );
                            let row_focused = resp.has_focus() || focus == i + 1;
                            if row_focused {
                                ui.painter().rect_filled(row_rect, CornerRadius::same(radius::CONTROL), p.hover);
                                if resp.has_focus() {
                                    resp.scroll_to_me(Some(Align::Center));
                                }
                            }
                            if row_focused {
                                widgets::focus_ring(ui, row_rect, &resp, radius::CONTROL);
                            }
                            let key_rect = Rect::from_min_size(row_rect.min, Vec2::new(keys_width, HELP_ROW_H));
                            let mut key_ui = ui.new_child(
                                egui::UiBuilder::new().max_rect(key_rect).layout(Layout::left_to_right(Align::Center)),
                            );
                            key_ui.spacing_mut().item_spacing.x = 4.0;
                            for key in hint.keys {
                                let _ = widgets::kbd(&mut key_ui, key);
                            }
                            let label_x = row_rect.left() + keys_width + 8.0;
                            let label_max = (row_rect.right() - label_x - 4.0).max(20.0);
                            let fitted = elide_to_width(ui, hint.label, FontId::proportional(13.0), label_max);
                            ui.painter().text(
                                egui::pos2(label_x, row_rect.center().y),
                                Align2::LEFT_CENTER,
                                fitted,
                                FontId::proportional(13.0),
                                p.weak,
                            );
                            let accessible = format!("{}: {}", hint.keys.join(" "), hint.label);
                            resp.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, accessible.clone()));
                            if i + 1 < items.len() {
                                ui.add_space(HELP_ROW_GAP);
                            }
                        }
                    });
                    ui.add_space(HELP_NOTE_GAP);
                    // Примечание — фиксированной высоты `HELP_NOTE_H`, как считает
                    // `help_layout`: строка подписи не растягивает панель сверх места,
                    // оставленного вызывающим.
                    let (note_rect, _) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), HELP_NOTE_H), Sense::hover());
                    let note = elide_to_width(ui, panel.note, FontId::proportional(11.5), note_rect.width());
                    ui.painter().text(
                        note_rect.left_center(),
                        Align2::LEFT_CENTER,
                        note,
                        FontId::proportional(11.5),
                        p.faint,
                    );
                });
        });
    if close_clicked {
        closed = true;
    }
    closed
}

/// Одну строку обрезать многоточием под бюджет ширины: строку целиком,
/// если влезает, иначе с конца — пока «…» не влезет (`max_w < 20` —
/// строка целиком, как у вызывающих с фиксированным бюджетом).
fn elide_to_width(ui: &Ui, s: &str, font: FontId, max_w: f32) -> String {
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

// ─── Многострочные сообщения ────────────────────────────────────────────────

/// Высота блока [`message_block`] по длине текста: в строке моноширинного
/// текста помещается около `chars_per_line` символов — длинный текст
/// занимает несколько строк, и высота растёт ровно под него (строка 16),
/// с полом 152 (заголовок + одна строка + кнопки) и базой 120.
/// Вызывающий задаёт `chars_per_line` по своей ширине окна.
pub fn message_block_height(text_chars: usize, chars_per_line: f32) -> f32 {
    let lines = (text_chars as f32 / chars_per_line.max(1.0)).ceil().max(1.0);
    (120.0 + lines * 16.0).max(152.0)
}

/// Блок предупреждения или ошибки: мягкая подложка тона с кромкой того же
/// цвета на 35 %, радиус карточки, поля 12. Сверху иконка тона и заголовок
/// полужирным 14, под ним многострочный моноширинный текст (технические
/// значения — как в [`widgets::mono`]), ниже — действия вызывающего у
/// правого края (`actions`: главное действие — Primary справа, отмена
/// левее с зазором 8). Пустой текст пропускается вместе с его зазором.
pub fn message_block(ui: &mut Ui, tone: Tone, title: &str, body: &str, actions: impl FnOnce(&mut Ui)) {
    let p = Palette::of(ui);
    let color = tone.color(&p);
    egui::Frame::new()
        .fill(p.soft(color))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.35)))
        .corner_radius(radius::CARD)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                icons::paint(ui.painter(), icon_rect, tone.icon(), color);
                ui.add_space(6.0);
                ui.label(RichText::new(title).font(semibold(14.0)).color(p.text));
            });
            if !body.is_empty() {
                ui.add_space(4.0);
                widgets::mono(ui, body, None);
            }
            ui.add_space(8.0);
            // Действия по киту: главное справа, отмена левее.
            ui.with_layout(Layout::right_to_left(Align::Center), actions);
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeChoice;
    use eframe::egui::{
        Context, Event, Key, Modifiers, MouseWheelUnit, PointerButton, Pos2, RawInput, Rect, TouchPhase,
        accesskit::{Action, Role},
    };

    /// Пространство id панели справки в тестах.
    const SALT: &str = "help-test";
    /// Имя крестика панели — то, что читает диктор.
    const CLOSE_LABEL: &str = "Закрыть помощь";
    /// Примечание внизу панели.
    const NOTE: &str = "Esc — закрыть помощь";
    /// Высота, которую вызывающий оставляет под строку подсказок.
    const RESERVED: f32 = 44.0;

    /// Восемь сочетаний: на минимальной высоте окна список не помещается
    /// целиком и обязан прокручиваться.
    const HINTS: &[KeyHint<'static>] = &[
        KeyHint { keys: &["Ctrl", "Shift", "K"], label: "Открыть настройки" },
        KeyHint { keys: &["↑"], label: "Прокрутить вверх" },
        KeyHint { keys: &["Enter"], label: "Запустить строку" },
        KeyHint { keys: &["F1"], label: "Закрепить окно" },
        KeyHint { keys: &["Esc"], label: "Закрыть окно" },
        KeyHint { keys: &["Ctrl", "F"], label: "Найти строку" },
        KeyHint { keys: &["Tab"], label: "Следующее поле" },
        KeyHint { keys: &["Space"], label: "Отметить строку" },
    ];

    fn context() -> Context {
        let ctx = Context::default();
        crate::install(&ctx, crate::Accent::BLUE, ThemeChoice::Dark);
        // Без анимации появления области: кадры идут без хода времени, и панель иначе
        // осталась бы полупрозрачной, а цвета её фигур — размытыми.
        ctx.all_styles_mut(|s| s.animation_time = 0.0);
        ctx.enable_accesskit();
        ctx
    }

    fn run(ctx: &Context, screen: Vec2, events: Vec<Event>, mut add: impl FnMut(&mut Ui)) -> egui::FullOutput {
        let input =
            RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), events, ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| add(ui));
        out.textures_delta.clear();
        out
    }

    fn key(key: Key) -> Vec<Event> {
        vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]
    }

    /// Щелчок левой кнопкой в `pos`: подвести, нажать, отпустить — три кадра.
    fn click(pos: Pos2) -> [Vec<Event>; 3] {
        let button =
            |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        [vec![Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]]
    }

    /// Виджет из дерева доступности кадра: имя, место, доступность.
    struct Widget {
        name: String,
        rect: Rect,
        enabled: bool,
        role: Role,
        clicks: bool,
    }

    fn widgets(out: &egui::FullOutput) -> Vec<Widget> {
        let mut found = Vec::new();
        let Some(update) = out.platform_output.accesskit_update.as_ref() else {
            return found;
        };
        for (_, node) in &update.nodes {
            let Some(bounds) = node.bounds() else { continue };
            let name = node.label().or(node.value()).unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            found.push(Widget {
                name: name.to_owned(),
                rect: Rect::from_min_max(
                    Pos2::new(bounds.x0 as f32, bounds.y0 as f32),
                    Pos2::new(bounds.x1 as f32, bounds.y1 as f32),
                ),
                enabled: !node.is_disabled(),
                role: node.role(),
                clicks: node.supports_action(Action::Click),
            });
        }
        found
    }

    fn widget<'a>(found: &'a [Widget], name: &str) -> &'a Widget {
        found.iter().find(|w| w.name == name).unwrap_or_else(|| {
            panic!("в дереве доступности нет «{name}»: {:?}", found.iter().map(|w| &w.name).collect::<Vec<_>>())
        })
    }

    /// Нарисованные за кадр тексты с их прямоугольниками.
    fn texts(out: &egui::FullOutput) -> Vec<(String, Rect)> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => {
                    Some((text.galley.text().to_owned(), Rect::from_min_size(text.pos, text.galley.size())))
                }
                _ => None,
            })
            .collect()
    }

    fn text<'a>(found: &'a [(String, Rect)], needle: &str) -> &'a Rect {
        found.iter().find(|(text, _)| text == needle).map(|(_, rect)| rect).unwrap_or_else(|| {
            panic!("нет текста «{needle}»: {:?}", found.iter().map(|(text, _)| text).collect::<Vec<_>>())
        })
    }

    /// Кадр панели справки; `true` — закрыли в этом кадре.
    fn panel_frame(ctx: &Context, screen: Vec2, events: Vec<Event>) -> (bool, egui::FullOutput) {
        let mut closed = false;
        let out = run(ctx, screen, events, |ui| {
            closed = help_panel(
                ui,
                &HelpPanel {
                    title: "Клавиши",
                    close_label: CLOSE_LABEL,
                    note: NOTE,
                    items: HINTS,
                    content: Rect::from_min_size(Pos2::ZERO, screen),
                    focus: 0,
                    scroll_focus: false,
                    reserved_bottom_h: RESERVED,
                    id_salt: SALT,
                },
            );
        });
        (closed, out)
    }

    /// Несколько кадров подряд: место и размеры панели устоялись.
    fn settle(ctx: &Context, screen: Vec2) -> (bool, egui::FullOutput) {
        let mut probe = panel_frame(ctx, screen, vec![]);
        for _ in 0..2 {
            probe = panel_frame(ctx, screen, vec![]);
        }
        probe
    }

    /// Прямоугольник панели в окне.
    fn panel_rect(ctx: &Context) -> Rect {
        ctx.memory(|m| m.area_rect(Id::new((SALT, "area")))).expect("панель не показана")
    }

    /// Нарисованная поверхность панели (`popup`): её ширина и высота без кромки и тени,
    /// которые попадают в прямоугольник области. Кадр с тенью кладёт прямоугольник
    /// в общий `Shape::Vec`, поэтому обход рекурсивный; из совпавших по цвету берётся
    /// самый широкий — чипы клавиш рисуются той же поверхностью.
    fn panel_surface(ctx: &Context, out: &egui::FullOutput) -> Rect {
        fn walk(shape: &egui::Shape, fill: Color32, found: &mut Option<Rect>) {
            match shape {
                egui::Shape::Rect(r) if r.fill == fill => {
                    if found.is_none_or(|rect| r.rect.width() > rect.width()) {
                        *found = Some(r.rect);
                    }
                }
                egui::Shape::Vec(items) => {
                    for item in items {
                        walk(item, fill, found);
                    }
                }
                _ => {}
            }
        }
        let fill = Palette::of_ctx(ctx).popup;
        let mut found = None;
        for clipped in &out.shapes {
            walk(&clipped.shape, fill, &mut found);
        }
        found.expect("поверхность панели не нарисована")
    }

    /// Кадр строки подсказок с кнопкой справки справа.
    fn row_frame(ctx: &Context, screen: Vec2, events: Vec<Event>, hints: &[KeyHint<'_>]) -> (bool, egui::FullOutput) {
        let mut answer = false;
        let out = run(ctx, screen, events, |ui| {
            answer =
                key_hints_row(ui, hints, |ui| widgets::button(ui, widgets::Kind::Ghost, None, "Все клавиши").clicked())
                    .1;
        });
        (answer, out)
    }

    /// Панель висит у правого нижнего края над зарезервированной строкой:
    /// отступы 14 справа и 12 над ней, ширина 300, на узком окне — пол 220.
    #[test]
    fn the_help_panel_hangs_above_the_hint_row_at_the_right_bottom() {
        for (screen, width) in [(Vec2::new(420.0, 700.0), 300.0), (Vec2::new(240.0, 700.0), 220.0)] {
            let ctx = context();
            let (_, probe) = settle(&ctx, screen);
            let rect = panel_rect(&ctx);
            let surface = panel_surface(&ctx, &probe);
            assert!(
                (rect.right() - (screen.x - 14.0)).abs() < 1.0,
                "правый край панели {rect:?} не в 14 от края окна шириной {}",
                screen.x
            );
            assert!(
                (rect.bottom() - (screen.y - RESERVED - 12.0)).abs() < 1.0,
                "низ панели {rect:?} не в 12 над строкой подсказок"
            );
            // Кромка кадра 1 px с каждой стороны: видимая поверхность шире сетки панели на 2.
            assert!(
                (surface.width() - 2.0 - width).abs() < 0.5,
                "ширина панели {} вместо {width}",
                surface.width() - 2.0
            );
            assert!(
                (surface.height() - 2.0 - 266.0).abs() < 0.5,
                "панель из восьми пунктов высотой {} вместо 266",
                surface.height() - 2.0
            );
        }
    }

    /// На минимальной высоте окна панель укладывается в окно: шапка и
    /// примечание на месте, список прокручивается колесом, а не вылезает.
    #[test]
    fn a_short_window_scrolls_the_list_between_the_pinned_header_and_note() {
        let ctx = context();
        let screen = Vec2::new(380.0, 220.0);
        let (_, probe) = settle(&ctx, screen);
        let rect = panel_rect(&ctx);
        assert!(rect.top() >= 0.0 && rect.bottom() <= screen.y, "панель вышла за окно: {rect:?}");
        let surface = panel_surface(&ctx, &probe);
        assert!((surface.height() - 2.0 - 156.0).abs() < 0.5, "панель не ужалась под окно: {}", surface.height() - 2.0);
        let drawn = texts(&probe);
        let title = text(&drawn, "Клавиши");
        assert!(title.top() >= rect.top() && title.bottom() <= rect.top() + 12.0 + 24.0, "шапка не закреплена");
        let note = text(&drawn, NOTE);
        assert!(note.bottom() <= rect.bottom() && note.top() >= rect.bottom() - 30.0, "примечание уехало: {note:?}");
        let last = text(&drawn, "Отметить строку");
        assert!(last.top() > rect.bottom(), "восьмой пункт виден без прокрутки: {last:?}");

        // Колесо над списком двигает только его: шапка остаётся на месте.
        let list = Pos2::new(rect.center().x, rect.top() + 12.0 + 24.0 + 8.0 + 20.0);
        let _ = panel_frame(&ctx, screen, vec![Event::PointerMoved(list)]);
        let wheel = Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -120.0),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        };
        let (_, mut probe) = panel_frame(&ctx, screen, vec![wheel]);
        for _ in 0..6 {
            probe = panel_frame(&ctx, screen, vec![]).1;
        }
        let drawn = texts(&probe);
        let moved = text(&drawn, "Отметить строку");
        assert!(moved.top() < last.top() - 5.0, "список не прокрутился: {} → {}", last.top(), moved.top());
        let title_after = text(&drawn, "Клавиши");
        assert!((title_after.top() - title.top()).abs() < 0.5, "шапка уехала вместе со списком");
    }

    /// Колонка клавиш общая под самый широкий набор: все описания начинаются
    /// на одном x, правее клавиш.
    #[test]
    fn all_descriptions_start_after_one_shared_keys_column() {
        let ctx = context();
        let screen = Vec2::new(420.0, 700.0);
        let (_, probe) = settle(&ctx, screen);
        let drawn = texts(&probe);
        let settings = text(&drawn, "Открыть настройки");
        let up = text(&drawn, "Прокрутить вверх");
        let run = text(&drawn, "Запустить строку");
        assert!(
            (settings.left() - up.left()).abs() < 0.5 && (settings.left() - run.left()).abs() < 0.5,
            "описания не на одной колонке: {} {} {}",
            settings.left(),
            up.left(),
            run.left()
        );
        let ctrl = text(&drawn, "Ctrl");
        let shift = text(&drawn, "Shift");
        let k = text(&drawn, "K");
        assert!(ctrl.left() < shift.left() && shift.left() < k.left(), "клавиши не в порядке слева направо");
        assert!(settings.left() > k.right() + 2.0, "описание начинается поверх клавиш");
    }

    /// Крестик назван для диктора, стоит в шапке 24 и закрывает панель щелчком
    /// (2.5: доступное имя крестика и результат закрытия).
    #[test]
    fn the_close_button_is_named_for_screen_readers_and_closes_on_click() {
        let ctx = context();
        let screen = Vec2::new(420.0, 700.0);
        let (_, probe) = settle(&ctx, screen);
        let found = widgets(&probe);
        let close = widget(&found, CLOSE_LABEL);
        assert_eq!(close.role, Role::Button, "крестик не кнопка для диктора");
        assert!(close.enabled && close.clicks, "крестик не принимает активацию");
        assert!(
            (close.rect.width() - 24.0).abs() < 1.0 && (close.rect.height() - 24.0).abs() < 1.0,
            "крестик не 24×24: {:?}",
            close.rect
        );
        let rect = panel_rect(&ctx);
        assert!(rect.contains_rect(close.rect), "крестик вне панели: {:?} в {rect:?}", close.rect);
        let mut closed = false;
        for events in click(close.rect.center()) {
            closed = panel_frame(&ctx, screen, events).0;
        }
        assert!(closed, "щелчок по крестику не закрыл панель");
    }

    /// Enter на крестике в фокусе закрывает панель — тот же путь, что щелчок.
    #[test]
    fn enter_on_the_focused_close_button_closes_the_panel() {
        let ctx = context();
        let screen = Vec2::new(420.0, 700.0);
        settle(&ctx, screen);
        ctx.memory_mut(|m| m.request_focus(help_close_id(SALT)));
        let (closed, _) = panel_frame(&ctx, screen, vec![]);
        assert!(!closed, "панель закрылась без нажатия");
        let (closed, _) = panel_frame(&ctx, screen, key(Key::Enter));
        assert!(closed, "Enter на крестике не закрыл панель");
    }

    /// Щелчок мимо панели закрывает её (подложка блокирует окно), щелчок по
    /// самой панели — нет.
    #[test]
    fn a_click_on_the_backdrop_closes_the_panel_and_a_click_inside_does_not() {
        let screen = Vec2::new(420.0, 700.0);

        let ctx = context();
        settle(&ctx, screen);
        let mut closed = false;
        for events in click(Pos2::new(8.0, 8.0)) {
            closed = panel_frame(&ctx, screen, events).0;
        }
        assert!(closed, "щелчок мимо панели её не закрыл");

        let ctx = context();
        settle(&ctx, screen);
        let rect = panel_rect(&ctx);
        let mut closed = false;
        for events in click(Pos2::new(rect.center().x, rect.top() + 4.0)) {
            closed = panel_frame(&ctx, screen, events).0;
        }
        assert!(!closed, "щелчок по панели её закрыл");
    }

    /// Строка подсказок: группы слева в порядке «клавиши — подпись», между
    /// ними «·», правый слот у правого края и отвечает на щелчок.
    #[test]
    fn the_hints_row_keeps_groups_in_order_and_the_right_slot_at_the_edge() {
        let ctx = context();
        let screen = Vec2::new(420.0, 200.0);
        let hints = [KeyHint { keys: &["Ctrl", "K"], label: "Найти" }, KeyHint { keys: &["Esc"], label: "Закрыть" }];
        let _ = row_frame(&ctx, screen, vec![], &hints);
        let (_, out) = row_frame(&ctx, screen, vec![], &hints);
        let drawn = texts(&out);
        let ctrl = text(&drawn, "Ctrl");
        let k = text(&drawn, "K");
        let find = text(&drawn, "Найти");
        let dot = text(&drawn, "·");
        let esc = text(&drawn, "Esc");
        let close = text(&drawn, "Закрыть");
        assert!(ctrl.left() < k.left() && k.left() < find.left(), "группа клавиш не в порядке");
        assert!(
            find.left() < dot.left() && dot.left() < esc.left() && esc.left() < close.left(),
            "группы не разделены по порядку"
        );
        assert!(ctrl.top() >= 8.0 && ctrl.top() < 24.0, "строка не отступила 8 сверху: {:?}", ctrl);
        let found = widgets(&out);
        let button = widget(&found, "Все клавиши");
        assert!((screen.x - button.rect.right()).abs() < 1.0, "правый слот не у правого края: {:?}", button.rect);
        let mut answer = false;
        for events in click(button.rect.center()) {
            answer = row_frame(&ctx, screen, events, &hints).0;
        }
        assert!(answer, "правый слот не ответил на щелчок");
    }
}
