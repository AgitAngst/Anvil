//! Контейнеры набора: карточка ([`Card`], рамка — [`card_frame_style`]),
//! разделитель ([`Divider`]), баннер ([`Banner`]) и пустое состояние
//! ([`EmptyState`]) — перенос `card_frame`/`card`/`divider`/`banner`/
//! `empty_state` из `crates/anvil-ui/src/widgets.rs` (строки 253–323 там).
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md` §4/§7:
//! карточка — `card`, рамка 1 `border`, скругление 10 (`CARD`), поля 16;
//! баннер — мягкая подложка тона (`soft`, 16 % тёмная / 12 % светлая), рамка
//! 1 тем же тоном с прозрачностью 0.35, скругление 10, поля 14 × 10, значок
//! 18 тоном, заголовок полужирным 14 `text`, текст 13.5 `weak` многоточием
//! (полный — в `aria_description` и подсказке родителя), действия справа;
//! разделитель — линия 1 `border` на всю ширину; пустое состояние — круг 44
//! `raised`, значок 22 `weak`, отступ сверху 24, между значком и заголовком
//! 10, заголовок полужирным 15 `text`, текст 13 `weak`, снизу 24. Движения
//! нет: контейнеры статичны и кадров не просят при любом «меньше движения».
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1: палитра,
//! `id` узла и имя для диктора — обязательные аргументы именованных
//! конструкторов, роль ставит конструктор. Карточка и пустое состояние —
//! `Group`; баннер — `Alert` у `Danger` и `Status` у остальных тонов (как
//! тосты набора): состояние, которое касается всего экрана, диктор должен
//! объявить, а цвет его не несёт один — рядом значок тона и заголовок.
//! Разделитель — явная декоративность без узла: у него нет `id`, роли и
//! остановки Tab, как линия в egui-наборе. Фокуса и Tab у всех четырёх нет:
//! это не управляющие элементы, действия внутри (кнопки баннера) — свои
//! остановки вызывающего.
//!
//! Подпись на экране и имя для диктора — разные вещи: заголовок баннера и
//! пустого состояния задаётся отдельно, имя собирает вызывающий на своём
//! языке (`tr(lang, "…")`). Карточки не вкладываются друг в друга
//! (`docs/STYLE.md` §7) — набор это не запрещает типом, но правило вида
//! говорит: содержимое карточки — заголовок, строки и пояснения, а не
//! ещё одна карточка.
//!
//! Подключение:
//!
//! ```text
//! // в lib.rs набора:
//! pub mod widgets_container;
//! pub use widgets_container::{Banner, Card, Divider, EmptyState, card_frame_style};
//!
//! Card::new(palette, "build-card", tr(lang, "Сборка"))
//!     .child(CardTitle::new(palette, "build-card-title", tr(lang, "Сборка"), Icon::Hammer))
//!     .child(Note::new(palette, "build-card-note", "…").label(tr(lang, "…")))
//! Divider::new(palette)
//! Banner::new(palette, "update-banner", tr(lang, "Доступно обновление"), Tone::Accent, tr(lang, "Доступно обновление"))
//!     .text(tr(lang, "Вышла новая версия"))
//!     .actions(Button::primary(palette, "update-now", tr(lang, "Обновить")).focus(…)
//!         .on_click(cx, |this, _w, cx| { … }))
//! EmptyState::new(palette, "empty-notes", tr(lang, "Заметок пока нет"), Icon::File, tr(lang, "Заметок пока нет"))
//!     .text(tr(lang, "Здесь появятся заметки"))
//! ```

use gpui::prelude::*;
use gpui::{AnyElement, App, ElementId, Rgba, Role, SharedString, StyleRefinement, Window, div};

use crate::icons::Icon;
use crate::palette::{Palette, over};
use crate::sizes;
use crate::types::Tone;
use crate::typography::{NOTE, Role as TextRole};

/// Личность именованного контейнера: статическая пара `id`/имя или
/// списочная — составной [`ElementId`] и владеющее имя.
struct Identity {
    id: ElementId,
    name: SharedString,
}

impl Identity {
    fn named(id: &'static str, name: &'static str) -> Identity {
        assert!(!name.is_empty(), "контейнер без имени для диктора");
        Identity { id: ElementId::from(id), name: SharedString::from(name) }
    }

    fn at(id: ElementId, name: impl Into<SharedString>) -> Identity {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "контейнер без имени для диктора");
        Identity { id, name }
    }
}

/// Цвет GPUI из канала палитры (как `col` в соседних модулях).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Цвет тона по палитре (как `Tone::color` в egui-наборе): нейтральный —
/// `weak`, акцентный — `accent_text`, дальше статусные токены.
fn tone_color(palette: &Palette, tone: Tone) -> Rgba {
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

/// Значок тона (как `Tone::icon` в egui-наборе).
fn tone_icon(tone: Tone) -> Icon {
    match tone {
        Tone::Neutral | Tone::Accent => Icon::Info,
        Tone::Success => Icon::Check,
        Tone::Warning | Tone::Danger => Icon::Warning,
    }
}

/// Роль баннера тона: ошибка объявляется утверждающе, остальные — вежливо,
/// как у тостов набора ([`crate::toast`]).
fn tone_role(tone: Tone) -> Role {
    if tone == Tone::Danger { Role::Alert } else { Role::Status }
}

/// Рамка карточки стилем: `card`, рамка 1 `border`, скругление 10 (`CARD`).
/// Та же тройка чисел, что `card_frame` в egui-наборе; поля 16 ([`sizes::CARD_PAD`])
/// ставит сама карточка ([`Card`]), а не стиль, — функцией пользуются
/// места, которым нужна та же рамка без компонента, и тесты.
pub fn card_frame_style(palette: &Palette) -> StyleRefinement {
    StyleRefinement::default()
        .bg(col(palette.card))
        .border_1()
        .border_color(col(palette.border))
        .rounded(sizes::px(sizes::RADIUS_CARD))
}

/// Карточка на всю доступную ширину: группа связанных сведений с полями 16.
/// Содержимое добавляется [`Card::child`] по одному элементу (заголовок,
/// строки, пояснения); промежутки между ними — как у родителя вызывающего.
/// Вложенная карточка — нарушение вида (`docs/STYLE.md` §7), не типа.
#[derive(IntoElement)]
pub struct Card {
    identity: Identity,
    palette: Palette,
    children: Vec<AnyElement>,
}

impl Card {
    /// Карточка: палитра, `id` узла и имя для диктора — обязательны.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> Card {
        Card { identity: Identity::named(id, name), palette, children: Vec::new() }
    }

    /// Карточка в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Card {
        Card { identity: Identity::at(id, name), palette, children: Vec::new() }
    }

    /// Содержимое карточки: ещё один элемент в общий столбец (без зазора —
    /// промежутки ставит вызывающий вложенными строками).
    pub fn child(mut self, content: impl IntoElement) -> Card {
        self.children.push(content.into_any_element());
        self
    }

    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn element_id(&self) -> ElementId {
        self.identity.id.clone()
    }

    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn accessible_name(&self) -> SharedString {
        self.identity.name.clone()
    }
}

impl RenderOnce for Card {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        div()
            .id(self.identity.id)
            .role(Role::Group)
            .aria_label(self.identity.name)
            .w_full()
            .flex()
            .flex_col()
            .p(sizes::px(sizes::CARD_PAD))
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .border_1()
            .border_color(col(palette.border))
            .bg(col(palette.card))
            .children(self.children)
            .into_any_element()
    }
}

/// Горизонтальный разделитель: линия 1 `border` на всю ширину. Декоративен:
/// без `id`, роли и остановки Tab — как `divider` в egui-наборе. Именованного
/// варианта нет: диктору линия не нужна, смысл несёт соседний текст.
#[derive(IntoElement)]
pub struct Divider {
    palette: Palette,
}

impl Divider {
    /// Разделитель: палитра обязательна, имени нет по построению.
    pub fn new(palette: Palette) -> Divider {
        Divider { palette }
    }
}

impl RenderOnce for Divider {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div().w_full().h(sizes::px(DIVIDER_H)).flex_none().bg(col(self.palette.border)).into_any_element()
    }
}

/// Толщина разделителя, px (в egui-наборе зона выделяется высотой 1).
const DIVIDER_H: f32 = 1.0;
/// Зазор значок–заголовок баннера, px (`add_space(4.0)` в egui-наборе).
const BANNER_ICON_GAP: f32 = 4.0;
/// Заголовок баннера: полужирный 14 (как `semibold(14.0)` в egui-наборе).
const BANNER_TITLE: TextRole = TextRole::semibold(14.0);
/// Текст баннера: 13.5 обычным (как `RichText::size(13.5)` в egui-наборе);
/// в шкале набора такой ступени нет, поэтому роль заведена здесь.
const BANNER_TEXT: TextRole = TextRole::new(13.5);
/// Прозрачность рамки баннера (`gamma_multiply(0.35)` в egui-наборе).
const BANNER_STROKE_ALPHA: f32 = 0.35;

/// Мягкая заливка баннера поверх подложки `under` — каким глаз видит цвет
/// полупрозрачной подложки из тона на фоне под баннером. Тесты контраста
/// берут именно её: текст баннера читается на ней, а не на чистом тоне.
#[allow(dead_code)] // читают тесты; рендер баннера идёт через мягкую подложку напрямую
fn banner_fill_on(palette: &Palette, tone: Tone, under: Rgba) -> Rgba {
    over(palette.soft(tone_color(palette, tone)), under)
}

/// Рамка баннера: тон с прозрачностью 0.35 поверх подложки. Считается
/// чистой функцией, чтобы тест держал число, а не снимок.
fn banner_stroke(palette: &Palette, tone: Tone) -> Rgba {
    tone_color(palette, tone).opacity(BANNER_STROKE_ALPHA)
}

/// Баннер: состояние, которое касается всего экрана и держится, пока не
/// решено (доступно обновление, упал CI, есть правки). Ставится над
/// карточками; справа — одно-два действия ([`.actions`](Banner::actions)).
/// Два баннера подряд — уже перебор: вызывающий оставляет важнейший.
#[derive(IntoElement)]
pub struct Banner {
    identity: Identity,
    palette: Palette,
    tone: Tone,
    title: SharedString,
    text: Option<SharedString>,
    actions: Option<AnyElement>,
}

impl Banner {
    /// Баннер: палитра, `id`, имя для диктора, тон и заголовок — обязательны.
    /// Заголовок на экране по умолчанию совпадает с именем, но задаётся
    /// отдельно и никогда не выводится в имя автоматически.
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        tone: Tone,
        title: impl Into<SharedString>,
    ) -> Banner {
        Banner::at(palette, ElementId::from(id), name, tone, title)
    }

    /// Баннер в списке: составной `id`, владеющее имя и заголовок.
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        tone: Tone,
        title: impl Into<SharedString>,
    ) -> Banner {
        let title: SharedString = title.into();
        assert!(!title.is_empty(), "баннер без заголовка");
        Banner { identity: Identity::at(id, name), palette, tone, title, text: None, actions: None }
    }

    /// Текст баннера справа от заголовка: длинный обрезается многоточием
    /// одной строкой, полный уходит в `aria_description` узла. Без текста —
    /// только заголовок и действия.
    pub fn text(mut self, text: impl Into<SharedString>) -> Banner {
        self.text = Some(text.into());
        self
    }

    /// Действия справа (одно-два): вызывающий собирает строку кнопок набора
    /// сам — у баннера нет своих кнопок и своих фокусов.
    pub fn actions(mut self, actions: impl IntoElement) -> Banner {
        self.actions = Some(actions.into_any_element());
        self
    }

    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn element_id(&self) -> ElementId {
        self.identity.id.clone()
    }

    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn accessible_name(&self) -> SharedString {
        self.identity.name.clone()
    }
}

impl RenderOnce for Banner {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let tone = self.tone;
        let color = tone_color(&palette, tone);
        let mut banner = div()
            .id(self.identity.id)
            .role(tone_role(tone))
            .aria_label(self.identity.name)
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .px(sizes::px(sizes::BANNER_PAD_X))
            .py(sizes::px(sizes::BANNER_PAD_Y))
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .border_1()
            .border_color(col(banner_stroke(&palette, tone)))
            .bg(col(palette.soft(color)));
        if let Some(text) = &self.text {
            banner = banner.aria_description(text.clone());
        }
        let icon = tone_icon(tone).element(sizes::px(sizes::ICON_IN_BANNER), col(color));
        banner = banner.child(icon).child(div().flex_none().w(sizes::px(BANNER_ICON_GAP))).child(
            div()
                .flex_none()
                .font(BANNER_TITLE.font())
                .text_size(BANNER_TITLE.size_px())
                .text_color(col(palette.text))
                .child(self.title),
        );
        if let Some(text) = self.text {
            banner = banner.child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .ml(sizes::px(sizes::GAP_X))
                    .truncate()
                    .font(BANNER_TEXT.font())
                    .text_size(BANNER_TEXT.size_px())
                    .text_color(col(palette.weak))
                    .child(text),
            );
        } else {
            banner = banner.child(div().flex_1().min_w(sizes::px(0.0)));
        }
        if let Some(actions) = self.actions {
            banner = banner.child(div().flex_none().ml(sizes::px(sizes::GAP_X)).child(actions));
        }
        banner.into_any_element()
    }
}

/// Диаметр круга пустого состояния, px (в egui-наборе — круг радиуса 22).
const EMPTY_CIRCLE_D: f32 = 44.0;
/// Отступ сверху и снизу пустого состояния, px (`add_space(24.0)` в наборе).
const EMPTY_SPACE: f32 = 24.0;
/// Зазор круг–заголовок пустого состояния, px (`add_space(10.0)` в наборе).
const EMPTY_ICON_GAP: f32 = 10.0;
/// Заголовок пустого состояния: полужирный 15 (как `semibold(15.0)` в наборе).
const EMPTY_HEADING: TextRole = TextRole::semibold(15.0);

/// Пустое состояние: значок в круге, заголовок и что сделать дальше —
/// посередине. Пустой экран без объяснения не остаётся (`docs/STYLE.md` §7).
#[derive(IntoElement)]
pub struct EmptyState {
    identity: Identity,
    palette: Palette,
    icon: Icon,
    heading: SharedString,
    text: Option<SharedString>,
}

impl EmptyState {
    /// Пустое состояние: палитра, `id`, имя для диктора, значок и заголовок
    /// обязательны. Заголовок на экране задаётся отдельно от имени.
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        icon: Icon,
        heading: impl Into<SharedString>,
    ) -> EmptyState {
        EmptyState::at(palette, ElementId::from(id), name, icon, heading)
    }

    /// Пустое состояние в списке: составной `id`, владеющее имя и заголовок.
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        icon: Icon,
        heading: impl Into<SharedString>,
    ) -> EmptyState {
        let heading: SharedString = heading.into();
        assert!(!heading.is_empty(), "пустое состояние без заголовка");
        EmptyState { identity: Identity::at(id, name), palette, icon, heading, text: None }
    }

    /// Пояснение под заголовком: что сделать дальше, чтобы список наполнился.
    /// Без него — только круг, значок и заголовок.
    pub fn text(mut self, text: impl Into<SharedString>) -> EmptyState {
        self.text = Some(text.into());
        self
    }

    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn element_id(&self) -> ElementId {
        self.identity.id.clone()
    }

    #[allow(dead_code)] // только для тестов; рендер идёт через поля напрямую
    fn accessible_name(&self) -> SharedString {
        self.identity.name.clone()
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let circle = div()
            .w(sizes::px(EMPTY_CIRCLE_D))
            .h(sizes::px(EMPTY_CIRCLE_D))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(sizes::px(EMPTY_CIRCLE_D / 2.0))
            .bg(col(palette.raised))
            .child(self.icon.element(sizes::px(sizes::ICON_IN_EMPTY), col(palette.weak)));
        let mut state = div()
            .id(self.identity.id)
            .role(Role::Group)
            .aria_label(self.identity.name)
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .pt(sizes::px(EMPTY_SPACE))
            .pb(sizes::px(EMPTY_SPACE))
            .child(circle)
            .child(
                div()
                    .mt(sizes::px(EMPTY_ICON_GAP))
                    .font(EMPTY_HEADING.font())
                    .text_size(EMPTY_HEADING.size_px())
                    .text_color(col(palette.text))
                    .child(self.heading),
            );
        if let Some(text) = self.text {
            // Зазор заголовок→текст 6 — тот же item_spacing.y egui-вертикали:
            // в egui обе метки просто идут друг за другом с этим зазором.
            state = state.child(
                div()
                    .mt(sizes::px(sizes::GAP_Y))
                    .font(NOTE.font())
                    .text_size(NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(text),
            );
        }
        state.into_any_element()
    }
}

/// Текст баннера для тестов и присоединения: роль 13.5 — то же имя, что у
/// заголовка, одним местом.
#[allow(dead_code)]
fn banner_text_role() -> TextRole {
    BANNER_TEXT
}

/// Основной текст для пустого состояния — роль пояснения шкалы.
#[allow(dead_code)]
fn empty_text_role() -> TextRole {
    NOTE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::{Lang, tr};
    use crate::palette::Accent;

    fn palette_light() -> Palette {
        Palette::new(false, Accent::default())
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    #[test]
    #[allow(clippy::assertions_on_constants)] // константы набора, утверждение именно о значениях
    fn geometry_matches_anvil_ui() {
        assert_eq!(sizes::CARD_PAD, 16.0);
        assert_eq!(sizes::RADIUS_CARD, 10.0);
        assert_eq!(sizes::BANNER_PAD_X, 14.0);
        assert_eq!(sizes::BANNER_PAD_Y, 10.0);
        assert_eq!(sizes::ICON_IN_BANNER, 18.0);
        assert_eq!(sizes::ICON_IN_EMPTY, 22.0);
        assert_eq!(DIVIDER_H, 1.0);
        assert_eq!(BANNER_ICON_GAP, 4.0);
        assert_eq!(BANNER_TITLE.size, 14.0);
        assert!(BANNER_TITLE.semibold);
        assert_eq!(banner_text_role().size, 13.5);
        assert_eq!(EMPTY_CIRCLE_D, 44.0);
        assert_eq!(EMPTY_SPACE, 24.0);
        assert_eq!(EMPTY_ICON_GAP, 10.0);
        assert_eq!(EMPTY_HEADING.size, 15.0);
        assert!(EMPTY_HEADING.semibold);
        assert_eq!(empty_text_role().size, 13.0);
    }

    #[test]
    fn tone_maps_match_anvil_ui() {
        let p = palette_light();
        assert_eq!(tone_color(&p, Tone::Neutral), p.weak);
        assert_eq!(tone_color(&p, Tone::Accent), p.accent_text);
        assert_eq!(tone_color(&p, Tone::Success), p.success);
        assert_eq!(tone_color(&p, Tone::Warning), p.warning);
        assert_eq!(tone_color(&p, Tone::Danger), p.danger);
        assert_eq!(tone_icon(Tone::Neutral), Icon::Info);
        assert_eq!(tone_icon(Tone::Accent), Icon::Info);
        assert_eq!(tone_icon(Tone::Success), Icon::Check);
        assert_eq!(tone_icon(Tone::Warning), Icon::Warning);
        assert_eq!(tone_icon(Tone::Danger), Icon::Warning);
        assert_eq!(tone_role(Tone::Danger), Role::Alert);
        assert_eq!(tone_role(Tone::Warning), Role::Status);
        assert_eq!(tone_role(Tone::Neutral), Role::Status);
        let stroke = banner_stroke(&p, Tone::Danger);
        assert!((stroke.a - BANNER_STROKE_ALPHA).abs() < 1e-6, "рамка баннера — тон ×0.35");
        assert_eq!(stroke.r, p.danger.r);
    }

    /// Заголовок и текст баннера читаются на его мягкой подложке поверх
    /// фона и карточки — подложки, на которых баннер реально стоит.
    #[test]
    fn banner_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                    for under in [p.bg, p.card] {
                        let fill = banner_fill_on(&p, tone, under);
                        assert!(
                            contrast(p.text, fill) >= 4.5,
                            "заголовок баннера {tone:?} / {} / dark {dark}: {:.2}:1",
                            accent.name,
                            contrast(p.text, fill)
                        );
                        assert!(
                            contrast(p.weak, fill) >= 4.5,
                            "текст баннера {tone:?} / {} / dark {dark}: {:.2}:1",
                            accent.name,
                            contrast(p.weak, fill)
                        );
                        // Значок тона — графика: не слабее 3:1 к своей подложке.
                        assert!(
                            contrast(tone_color(&p, tone), fill) >= 3.0,
                            "значок баннера {tone:?} / {} / dark {dark}",
                            accent.name
                        );
                    }
                }
            }
        }
    }

    /// Карточка и разделитель — те же токены, что в egui: текст обычной
    /// карточкой читается на `card`, пустой значок виден на круге `raised`.
    #[test]
    fn card_and_empty_read_on_their_backgrounds() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                assert!(contrast(p.text, p.card) >= 4.5, "карточка / {} / {dark}", accent.name);
                assert!(contrast(p.weak, p.card) >= 4.5, "пояснение карточки / {} / {dark}", accent.name);
                assert!(
                    contrast(p.weak, p.raised) >= 3.0,
                    "значок пустого состояния на круге / {} / {dark}",
                    accent.name
                );
                assert_ne!(p.border, p.card, "разделитель на карточке виден / {dark}");
                assert_ne!(p.border, p.bg, "разделитель на фоне виден / {dark}");
            }
        }
    }

    #[test]
    fn card_frame_style_matches_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::VIOLET);
            let style = card_frame_style(&p);
            assert_eq!(style.border_color, Some(p.border.into()), "dark {dark}: рамка border");
            assert_eq!(
                style.background.as_ref().and_then(gpui::Fill::color),
                Some(p.card.into()),
                "dark {dark}: заливка card"
            );
            assert_eq!(style.corner_radii.top_left, Some(gpui::AbsoluteLength::Pixels(gpui::px(10.0))), "dark {dark}");
            assert_eq!(
                style.corner_radii.bottom_right,
                Some(gpui::AbsoluteLength::Pixels(gpui::px(10.0))),
                "dark {dark}"
            );
        }
    }

    #[test]
    fn constructors_keep_id_name_and_palette() {
        let light = palette_light();
        let card = Card::new(light, "build-card", tr(Lang::Ru, "Сборка"));
        assert_eq!(card.element_id(), ElementId::from("build-card"));
        assert_eq!(&*card.accessible_name(), "Сборка");
        assert!(!card.palette.dark, "палитра конструктора — переданная светлая");

        let banner = Banner::new(light, "update-banner", tr(Lang::En, "Сборка"), Tone::Accent, "Доступно обновление");
        assert_eq!(banner.element_id(), ElementId::from("update-banner"));
        assert!(!banner.palette.dark);

        let empty = EmptyState::new(light, "empty-notes", "Заметок пока нет", Icon::File, "Заметок пока нет")
            .text("Здесь появятся заметки");
        assert_eq!(&*empty.heading, "Заметок пока нет");
        assert_eq!(empty.text.as_deref(), Some("Здесь появятся заметки"));

        let listed = Card::at(light, ElementId::named_usize("card", 3), format!("Карточка {}", 3));
        assert_eq!(listed.element_id(), ElementId::named_usize("card", 3));
        assert_eq!(&*listed.accessible_name(), "Карточка 3");
    }

    #[test]
    #[should_panic(expected = "контейнер без имени для диктора")]
    fn empty_name_panics() {
        let _ = Card::new(palette_light(), "bad-card", "");
    }

    #[test]
    #[should_panic(expected = "баннер без заголовка")]
    fn empty_banner_title_panics() {
        let _ = Banner::new(palette_light(), "bad-banner", "Баннер", Tone::Neutral, "");
    }
}
