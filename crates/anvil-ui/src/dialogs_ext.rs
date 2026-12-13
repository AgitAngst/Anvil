//! Диалоги поверх окна — узкий вариант для окон ограниченной ширины:
//! спокойный кадр (`card`, кромка посредине `border`/`border_strong`, радиус
//! карточки, поля 14), универсальный диалог с прокручиваемой серединой и
//! закреплённым футером, подтверждение настраиваемой ширины и «О программе»
//! с текстурой знака и зарезервированной строкой состояния. Ширину контента
//! и высоты прокрутки задаёт вызывающий; поведение (Esc и щелчок по
//! затемнению — отмена) — как у `chrome::dialog` и `widgets::confirm`.

use eframe::egui::{self, Align, Color32, Layout, Margin, RichText, Sense, Stroke, Ui, Vec2};

use crate::chrome;
use crate::icons::Icon;
use crate::lang::tr;
use crate::surfaces_ext::surface_border;
use crate::theme::{Palette, radius, semibold};
use crate::widgets::{self, Kind};

/// Кадр диалогов — та же спокойная поверхность, что у групп на экране:
/// заливка `card`, кромка [`surface_border`], радиус карточки,
/// отступ 14 со всех сторон (заголовок — пояснение — группа полей — единый
/// футер кнопок).
pub fn modal_frame(ctx: &egui::Context) -> egui::Frame {
    let p = Palette::of_ctx(ctx);
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, surface_border(&p)))
        .corner_radius(radius::CARD)
        .shadow(ctx.global_style().visuals.window_shadow)
        .inner_margin(Margin::same(14))
}

/// Затемнение позади модального кадра.
fn backdrop(p: &Palette) -> Color32 {
    Color32::from_black_alpha(if p.dark { 150 } else { 90 })
}

/// Высота прокручиваемой группы полей диалога: на обычной высоте окна —
/// замерная `desired`, на минимальной диалог укладывается в окно —
/// шапка и закреплённый футер остаются на месте, поля прокручиваются.
/// `outside` — всё вне прокрутки (шапка, пояснение, закреплённые строки,
/// футер и поля кадра), минимум 56 px на саму прокрутку. `viewport_h` —
/// высота окна, снятая ДО `Modal` (внутри модалки `content_rect` уже
/// ограничен её собственной прокруткой и сжимается кадр за кадром).
pub fn dialog_scroll_h(viewport_h: f32, desired: f32, outside: f32) -> f32 {
    // 6 px запаса над и под диалогом, чтобы кромка не касалась краёв окна.
    let avail = viewport_h - 12.0 - outside;
    desired.min(avail).max(56.0)
}

/// Ряд кнопок диалога: главная справа, «Отмена» левее (паттерн `widgets::confirm`).
pub fn dialog_buttons(
    ui: &mut Ui,
    ctx: &egui::Context,
    primary_label: &str,
    primary_enabled: bool,
    primary_kind: Kind,
) -> (bool, bool) {
    let mut primary = false;
    let mut cancel = false;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.add_enabled_ui(primary_enabled, |ui| {
            if widgets::button(ui, primary_kind, None, primary_label).clicked() {
                primary = true;
            }
        });
        if widgets::button(ui, Kind::Secondary, None, tr(ctx, "Отмена")).clicked() {
            cancel = true;
        }
    });
    (primary, cancel)
}

/// Параметры универсального диалога ([`dialog`]).
pub struct DialogSpec<'a> {
    /// Идентификатор модального слоя.
    pub id: &'a str,
    /// Заголовок с крестиком справа; `None` — шапки нет.
    pub title: Option<&'a str>,
    /// Ширина контента внутри кадра.
    pub content_width: f32,
    /// Желаемая высота прокручиваемой середины (см. [`dialog_scroll_h`]).
    pub desired_scroll_h: f32,
    /// Начальный сдвиг прокрутки середины; 0 — без сдвига.
    pub scroll_offset: f32,
}

/// Итог универсального диалога за кадр.
pub struct DialogOutcome<R> {
    /// Значение, которое вернуло тело диалога.
    pub inner: R,
    /// Закрыть: крестик, Esc или щелчок по затемнению.
    pub closed: bool,
}

/// Универсальный диалог с закреплённым футером: заголовок с крестиком (если
/// задан), прокручиваемая середина между шапкой и футером — на минимальной
/// высоте окна диалог укладывается в окно, а футер и закреплённые строки
/// остаются на месте. `outside` замеряет внепрокруточную часть по `Ui`
/// кадра до прокрутки и возвращает её высоту; высота прокрутки считается
/// [`dialog_scroll_h`] по высоте окна до `Modal`. Закрывается крестиком,
/// Esc и щелчком по затемнению (`closed`).
pub fn dialog<R>(
    ctx: &egui::Context,
    spec: DialogSpec<'_>,
    outside: impl FnOnce(&mut Ui) -> f32,
    body: impl FnOnce(&mut Ui) -> R,
    footer: impl FnOnce(&mut Ui),
) -> DialogOutcome<R> {
    let p = Palette::of_ctx(ctx);
    let viewport_h = ctx.content_rect().height();
    let mut close = false;
    let response =
        egui::Modal::new(egui::Id::new(spec.id)).frame(modal_frame(ctx)).backdrop_color(backdrop(&p)).show(ctx, |ui| {
            ui.set_width(spec.content_width);
            // Межвиджетный вертикальный спейсинг обнулён: все зазоры диалога —
            // явные `add_space` вызывающего, иначе расчёт высоты прокрутки врёт.
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some(title) = spec.title {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).font(semibold(17.0)).color(p.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if widgets::icon_button(ui, Icon::Close, tr(ctx, "Закрыть")).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(8.0);
            }
            let outside_h = outside(ui);
            let scroll_h = dialog_scroll_h(viewport_h, spec.desired_scroll_h, outside_h);
            let mut scroll = egui::ScrollArea::vertical()
                .max_height(scroll_h)
                .min_scrolled_height(scroll_h)
                .auto_shrink([false, false]);
            if spec.scroll_offset > 0.0 {
                scroll = scroll.vertical_scroll_offset(spec.scroll_offset);
            }
            let inner = scroll.show(ui, body).inner;
            footer(ui);
            inner
        });
    // Закрытие снимаем до перемещения `inner`: иначе частично перемещённое значение.
    let closed = close || response.should_close();
    DialogOutcome { inner: response.inner, closed }
}

/// Диалог подтверждения настраиваемой ширины контента. Возвращает
/// `Some(true)` — подтвердили, `Some(false)` — отменили (кнопка «Отмена»,
/// Esc или щелчок по затемнению), `None` — диалог ещё открыт.
///
/// Необратимое подтверждается только здесь, и в теле пишется, что именно
/// произойдёт.
pub fn confirm(
    ctx: &egui::Context,
    id: &str,
    heading: &str,
    content_width: f32,
    body: impl FnOnce(&mut Ui),
    confirm_label: &str,
    danger: bool,
) -> Option<bool> {
    let p = Palette::of_ctx(ctx);
    let mut answer = None;
    let response =
        egui::Modal::new(egui::Id::new(id)).frame(modal_frame(ctx)).backdrop_color(backdrop(&p)).show(ctx, |ui| {
            ui.set_width(content_width);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(heading).font(semibold(17.0)).color(p.text));
            ui.add_space(8.0);
            body(ui);
            ui.add_space(12.0);
            let kind = if danger { Kind::Danger } else { Kind::Primary };
            let (primary, cancel) = dialog_buttons(ui, ctx, confirm_label, true, kind);
            if primary {
                answer = Some(true);
            }
            if cancel {
                answer = Some(false);
            }
        });
    if answer.is_none() && response.should_close() {
        answer = Some(false);
    }
    answer
}

/// Параметры окна «О программе» ([`about`]).
pub struct AboutSpec<'a> {
    /// Идентификатор модального слоя.
    pub id: &'a str,
    /// Ширина контента внутри кадра.
    pub content_width: f32,
    /// Имя программы.
    pub name: &'a str,
    /// Версия без префикса, обычно `env!("CARGO_PKG_VERSION")`.
    pub version: &'a str,
    /// Одна строка о том, что делает программа.
    pub tagline: &'a str,
    /// Текстура знака программы; `None` — знак рисует набор (`fallback_icon`).
    pub texture: Option<&'a egui::TextureHandle>,
    /// Значок запасного знака набора, когда текстуры нет.
    pub fallback_icon: Icon,
    /// Ссылка на код; пусто — ссылки нет.
    pub repository: &'a str,
    /// Строка о состоянии обновлений; место под ней зарезервировано всегда,
    /// поэтому её появление не двигает подпись «Часть семьи Anvil» под ней.
    pub status: Option<&'a str>,
    /// Доступна ли кнопка проверки обновлений в этом кадре.
    pub check_enabled: bool,
}

/// Итог окна «О программе» за кадр.
pub struct AboutOutcome {
    /// Нажата кнопка «Проверить обновления».
    pub check_clicked: bool,
    /// Закрыть по Esc или щелчку по затемнению.
    pub closed: bool,
}

/// Окно «О программе»: знак 56 (текстура вызывающего или `chrome::app_mark`),
/// имя, версия, строка о программе, кнопка проверки обновлений и
/// зарезервированная строка состояния под ней, необязательная ссылка на код
/// и подпись «Часть семьи Anvil». На минимальной высоте окна содержимое
/// прокручивается внутри кадра, кадр в окно укладывается. Закрывается Esc
/// и щелчком по затемнению.
pub fn about(ctx: &egui::Context, spec: AboutSpec<'_>) -> AboutOutcome {
    let p = Palette::of_ctx(ctx);
    let viewport_h = ctx.content_rect().height();
    let mut check_clicked = false;
    let response =
        egui::Modal::new(egui::Id::new(spec.id)).frame(modal_frame(ctx)).backdrop_color(backdrop(&p)).show(ctx, |ui| {
            ui.set_width(spec.content_width);
            // Содержимое прокручивается только на минимальной высоте окна:
            // на обычной прокрутка сжимается под содержимое (`auto_shrink`),
            // на минимальной диалог укладывается в окно вместо обрезки краёв.
            let about_h = dialog_scroll_h(viewport_h, 1000.0, 28.0);
            egui::ScrollArea::vertical().max_height(about_h).auto_shrink([false, true]).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    match spec.texture {
                        Some(handle) => {
                            ui.add(egui::Image::new(handle).fit_to_exact_size(Vec2::splat(56.0)));
                        }
                        None => {
                            chrome::app_mark(ui, spec.fallback_icon, 56.0);
                        }
                    }
                    ui.add_space(10.0);
                    ui.label(RichText::new(spec.name).font(semibold(20.0)).color(p.text));
                    ui.label(RichText::new(format!("{} {}", tr(ctx, "Версия"), spec.version)).size(13.0).color(p.weak));
                    ui.add_space(6.0);
                    ui.label(RichText::new(spec.tagline).color(p.text));
                    ui.add_space(12.0);
                    ui.add_enabled_ui(spec.check_enabled, |ui| {
                        if widgets::button(ui, Kind::Secondary, Some(Icon::Refresh), tr(ctx, "Проверить обновления"))
                            .clicked()
                        {
                            check_clicked = true;
                        }
                    });
                    // Строка статуса проверки зарезервирована всегда (как
                    // строки ошибок полей): её появление не двигает подпись
                    // «Часть семьи Anvil» под ней.
                    ui.add_space(4.0);
                    match spec.status {
                        Some(status) => {
                            widgets::note(ui, status);
                        }
                        None => {
                            let _ = ui.allocate_exact_size(Vec2::new(1.0, 18.0), Sense::hover());
                        }
                    }
                    ui.add_space(10.0);
                    if !spec.repository.is_empty() {
                        ui.hyperlink_to(RichText::new(tr(ctx, "Исходный код")).size(13.0), spec.repository);
                    }
                    ui.label(RichText::new(tr(ctx, "Часть семьи Anvil")).size(12.0).color(p.faint));
                });
            });
        });
    AboutOutcome { check_clicked, closed: response.should_close() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeChoice;
    use eframe::egui::{
        Context, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect,
        accesskit::{Action, Role},
    };

    fn context() -> Context {
        let ctx = Context::default();
        crate::install(&ctx, crate::Accent::BLUE, ThemeChoice::Dark);
        ctx.enable_accesskit();
        ctx
    }

    /// Один кадр `add` на экране `screen` с событиями `events`.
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

    /// Итог кадра [`dialog`] с замером высоты прокрутки и закрытия.
    struct Probe {
        body_h: f32,
        closed: bool,
        out: egui::FullOutput,
    }

    /// Кадр диалога: тело меряет свою высоту и просит 900 px, футер — главная
    /// и «Отмена».
    fn dialog_frame(ctx: &Context, screen: Vec2, events: Vec<Event>, desired: f32, outside: f32) -> Probe {
        let mut body_h = 0.0;
        let mut closed = false;
        let out = run(ctx, screen, events, |ui| {
            let outcome = dialog(
                ui.ctx(),
                DialogSpec {
                    id: "rule-editor",
                    title: Some("Редактор правила"),
                    content_width: 300.0,
                    desired_scroll_h: desired,
                    scroll_offset: 0.0,
                },
                |_| outside,
                |ui| {
                    body_h = ui.max_rect().height();
                    let _ = ui.allocate_space(Vec2::new(300.0, 900.0));
                },
                |ui| {
                    let ctx = ui.ctx().clone();
                    let _ = dialog_buttons(ui, &ctx, "Сохранить", true, Kind::Primary);
                },
            );
            closed = outcome.closed;
        });
        Probe { body_h, closed, out }
    }

    /// Несколько кадров диалога подряд: место модалки и её размеры устоялись.
    fn settle(ctx: &Context, screen: Vec2, desired: f32, outside: f32) -> Probe {
        let mut probe = dialog_frame(ctx, screen, vec![], desired, outside);
        for _ in 0..2 {
            probe = dialog_frame(ctx, screen, vec![], desired, outside);
        }
        probe
    }

    /// Кадр одного ряда футера без модалки: что он вернул и что видно диктору.
    fn footer_frame(
        ctx: &Context,
        screen: Vec2,
        events: Vec<Event>,
        enabled: bool,
    ) -> ((bool, bool), egui::FullOutput) {
        let mut answer = (false, false);
        let out = run(ctx, screen, events, |ui| {
            let ctx = ui.ctx().clone();
            answer = dialog_buttons(ui, &ctx, "Сохранить", enabled, Kind::Primary);
        });
        (answer, out)
    }

    /// На минимальной высоте окна прокрутка ужимается до пола 56, а заголовок,
    /// крестик и футер остаются в окне (2.7: диалог на минимальной высоте).
    #[test]
    fn a_short_window_keeps_the_scroll_at_its_floor_and_the_footer_on_screen() {
        let ctx = context();
        let screen = Vec2::new(420.0, 170.0);
        let probe = settle(&ctx, screen, 400.0, 110.0);
        assert!(!probe.closed, "диалог закрылся сам");
        assert!((probe.body_h - 56.0).abs() < 1.0, "прокрутка не ужалась до 56 px: {}", probe.body_h);
        let drawn = texts(&probe.out);
        let title = text(&drawn, "Редактор правила");
        assert!(title.top() >= 0.0 && title.bottom() <= screen.y, "заголовок вне окна: {title:?}");
        let found = widgets(&probe.out);
        let save = widget(&found, "Сохранить");
        assert!(save.rect.top() >= 0.0 && save.rect.bottom() <= screen.y, "футер вне окна: {:?}", save.rect);
        let close = widget(&found, tr(&ctx, "Закрыть"));
        assert!(close.rect.top() >= 0.0 && close.rect.bottom() <= screen.y, "крестик вне окна: {:?}", close.rect);
    }

    /// На обычной высоте прокрутка получает замеренную высоту, а не больше
    /// оставшегося места окна за вычетом запаса 6+6.
    #[test]
    fn the_scroll_gets_the_asked_height_until_the_window_runs_out() {
        let ctx = context();
        let screen = Vec2::new(720.0, 340.0);
        let wanted = settle(&ctx, screen, 380.0, 100.0);
        let room = 340.0 - 12.0 - 100.0;
        assert!((wanted.body_h - room).abs() < 1.5, "прокрутка {} вместо места окна {room}", wanted.body_h);
        let small = settle(&ctx, screen, 80.0, 100.0);
        assert!((small.body_h - 80.0).abs() < 1.5, "прокрутка не равна замеру: {}", small.body_h);
    }

    /// Главное действие стоит справа от «Отмены», в один ряд, у правого края,
    /// и щелчок по нему подтверждает.
    #[test]
    fn the_footer_puts_the_main_button_right_of_cancel() {
        let ctx = context();
        let screen = Vec2::new(420.0, 160.0);
        let _ = footer_frame(&ctx, screen, vec![], true);
        let (_, out) = footer_frame(&ctx, screen, vec![], true);
        let found = widgets(&out);
        let save = widget(&found, "Сохранить");
        let cancel = widget(&found, tr(&ctx, "Отмена"));
        assert_eq!(save.role, Role::Button, "главная не кнопка для диктора");
        assert!(save.clicks, "главная не принимает активацию");
        assert!(
            save.rect.center().x > cancel.rect.center().x + 8.0,
            "главная не правее отмены: {:?} и {:?}",
            save.rect,
            cancel.rect
        );
        assert!(
            (save.rect.center().y - cancel.rect.center().y).abs() < 1.0,
            "кнопки не в один ряд: {:?} и {:?}",
            save.rect,
            cancel.rect
        );
        assert!((screen.x - save.rect.right()).abs() < 1.0, "главная не у правого края: {:?}", save.rect);
        let mut last = (false, false);
        for events in click(save.rect.center()) {
            last = footer_frame(&ctx, screen, events, true).0;
        }
        assert_eq!(last, (true, false), "щелчок по главной не подтвердил");
    }

    /// Недоступная главная помечена для диктора и щелчок не подтверждает.
    #[test]
    fn a_disabled_main_button_is_named_for_screen_readers_and_ignores_clicks() {
        let ctx = context();
        let screen = Vec2::new(420.0, 160.0);
        let _ = footer_frame(&ctx, screen, vec![], false);
        let (_, out) = footer_frame(&ctx, screen, vec![], false);
        let found = widgets(&out);
        let save = widget(&found, "Сохранить");
        assert!(!save.enabled, "недоступная главная не помечена для диктора");
        let mut last = (false, false);
        for events in click(save.rect.center()) {
            last = footer_frame(&ctx, screen, events, false).0;
        }
        assert_eq!(last, (false, false), "недоступная главная сработала");
    }

    /// Esc и щелчок по затемнению закрывают диалог, щелчок внутри — нет.
    #[test]
    fn esc_and_a_backdrop_click_close_the_dialog_while_a_click_inside_does_not() {
        let screen = Vec2::new(420.0, 240.0);

        let ctx = context();
        settle(&ctx, screen, 120.0, 60.0);
        let probe = dialog_frame(&ctx, screen, key(Key::Escape), 120.0, 60.0);
        assert!(probe.closed, "Esc не закрыл диалог");

        let ctx = context();
        settle(&ctx, screen, 120.0, 60.0);
        let mut closed = false;
        for events in click(Pos2::new(6.0, 6.0)) {
            closed = dialog_frame(&ctx, screen, events, 120.0, 60.0).closed;
        }
        assert!(closed, "щелчок по затемнению не закрыл диалог");

        let ctx = context();
        settle(&ctx, screen, 120.0, 60.0);
        let mut closed = false;
        for events in click(Pos2::new(210.0, 120.0)) {
            closed = dialog_frame(&ctx, screen, events, 120.0, 60.0).closed;
        }
        assert!(!closed, "щелчок внутри диалога его закрыл");
    }

    /// Кадр диалогов — карточка набора: заливка `card`, кромка поверхности,
    /// радиус карточки, поля 14 (2.7: токены кадра).
    #[test]
    fn the_dialog_frame_keeps_the_card_surface_tokens() {
        let ctx = context();
        let p = Palette::of_ctx(&ctx);
        let frame = modal_frame(&ctx);
        assert_eq!(frame.fill, p.card, "заливка кадра не `card`");
        assert_eq!(frame.stroke.color, surface_border(&p), "кромка кадра не тон поверхности");
        assert_eq!(frame.stroke.width, 1.0, "кромка кадра не 1 px");
        assert_eq!(frame.corner_radius, egui::CornerRadius::same(radius::CARD), "радиус не карточки");
        assert_eq!(frame.inner_margin, egui::Margin::same(14), "поля кадра не 14");
    }
}
