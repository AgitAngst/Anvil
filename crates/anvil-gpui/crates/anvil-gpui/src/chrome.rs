//! Каркас окна: шапка ([`TopBar`]), строка состояния ([`StatusBar`]) и боковая
//! панель ([`SidePanel`]) — аналоги `top_bar`, `status_bar` и `side_panel` в
//! `anvil-ui` (`crates/anvil-ui/src/chrome.rs`). Диалогов и знака программы здесь
//! нет: это отдельные задачи этапа.

//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md` §4 и §6: шапка
//! высотой 56 ([`sizes::TOP_BAR_H`]) и строка состояния высотой 38
//! ([`sizes::STATUS_BAR_H`]) — `surface` с рамкой `border` 1 px только со стороны
//! основной области и полями 16 по бокам ([`sizes::BAR_PAD_X`]); боковая панель —
//! шириной 260 ([`sizes::SIDE_PANEL_W`], у Anvil — режим «Кузница»), `surface`,
//! поля 10 × 14 ([`sizes::SIDE_PAD_X`] / [`sizes::SIDE_PAD_Y`]), как рамка
//! `bar_frame` и панель в `anvil-ui`. `surface` непрозрачна, поэтому контраст
//! текста на ней не зависит от фона под панелью (тест ниже). Движения нет:
//! каркас статичен, кадров сам не просит, при «меньше движения» выглядит так же.

//! Слоты. Содержимое ставит вызывающий готовыми элементами набора — каркас
//! знает только геометрию полос и не знает, что внутри (программные действия,
//! проекты и настройки — забота программы, `docs/GPUI-KIT.md` §2.1):
//!
//! - [`TopBar`]: `leading` (знак и название, переключатель разделов),
//!   `center` (поиск) и `trailing` (глобальные действия справа). Слоты идут
//!   одной строкой по центру с зазором [`sizes::GAP_X`] между соседями;
//!   внутренняя раскладка каждого слота — на вызывающем.
//! - [`StatusBar`]: `leading` (ход работы, подсказка) и `trailing` (чипы
//!   запущенного, кнопка консоли).
//! - [`SidePanel`]: один вертикальный слот `content` — список или навигация
//!   целиком; прокрутку внутри, если она нужна, ставит вызывающий, как
//!   `ScrollArea` в сайдбаре Anvil.
//!
//! Сужение окна. У `RenderOnce` доступной ширины родителя при отрисовке нет —
//! как у `segmented_full` в [`crate::choice`], ширину передаёт вызывающий
//! [`TopBar::available_width`] / [`StatusBar::available_width`] /
//! [`SidePanel::available_width`]. Дальше сужение не прячет содержимое, а
//! сжимает его, и доступность при этом сохраняется:
//!
//! - у шапки и строки состояния гибкий слот (`center` у шапки, `leading` у
//!   строки) — `flex_1` с `min_w(0)`: он уступает место первым, обрезанное при
//!   этом не выпадает из дерева доступности и не теряет остановок Tab, а
//!   соседние слоты (`flex_none`) свою ширину не отдают. Тексты внутри слотов
//!   обрезаются своими компонентами по образцу набора (многоточие плюс полный
//!   текст в имени и подсказке);
//! - боковая панель при известной доступной ширине ужимается до неё
//!   ([`side_panel_width`]), а не выдавливает основную область за край окна;
//!   без доступной ширины — ровно заданная (по умолчанию 260).
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): конструкторы принимают
//! `id` узла и имя для диктора обязательными аргументами и сами ставят роль
//! и имя; создать полосу без имени нельзя. Роли — ориентиры (landmark) дерева
//! доступности, те же, что у accesskit-ролей ARIA в GPUI 0.3.0
//! (`gpui::Role` их реэкспортирует): шапка — [`Role::Banner`], строка состояния —
//! [`Role::ContentInfo`], боковая панель — [`Role::Complementary`]. Сами полосы
//! не интерактивны: фокуса и остановки Tab у них нет, свои остановки несут
//! элементы внутри слотов — сужение и перестановка слотов цикл Tab не ломают.
//! Имя полосы собирает вызывающий на своём языке (обычно `tr(lang, …)` из
//! словаря программы): у нескольких ориентиров одинаковые имена диктор не
//! различит, поэтому имена полос в окне должны различаться.
//!
//! Палитра — обязательный аргумент конструктора, как у
//! [`Button`](crate::buttons::Button): без неё полоса не собирается, запасной
//! темы нет.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора (при общей интеграции):
//! pub mod chrome;
//! pub use chrome::{SidePanel, StatusBar, TopBar};
//!
//! // отрисовка (palette и lang — из состояния вида программы):
//! TopBar::new(palette, "main-top-bar", tr(lang, "Шапка окна"))
//!     .leading(brand_and_mode)
//!     .center(search_field)
//!     .trailing(header_actions)
//! SidePanel::new(palette, "projects-panel", tr(lang, "Проекты"))
//!     .content(project_list)
//! StatusBar::new(palette, "main-status-bar", tr(lang, "Строка состояния"))
//!     .leading(status_line)
//!     .trailing(running_chips)
//! ```

use gpui::prelude::*;
use gpui::{AnyElement, Div, ElementId, Role, SharedString, Window, div};

use crate::palette::Palette;
use crate::sizes;

/// Цвет GPUI из канала палитры (как `col` в соседних модулях набора).
fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Личность полосы: `id` стабилен между кадрами, имя — владеющее. Декоративного
/// варианта у полосы нет осознанно: ориентир без имени в дереве не различим,
/// а молча оставить полосу без узла конструктор не даёт вовсе.
struct Landmark {
    id: ElementId,
    name: SharedString,
}

impl Landmark {
    fn new(id: &'static str, name: &'static str) -> Landmark {
        // assert!, не debug_assert!: пустое имя ориентира в release тоже ошибка.
        assert!(!name.is_empty(), "полоса окна без имени для диктора: {id}");
        Landmark { id: ElementId::from(id), name: SharedString::from(name) }
    }
}

/// Роль шапки в дереве доступности — верхний ориентир страницы.
const TOP_BAR_ROLE: Role = Role::Banner;
/// Роль строки состояния — нижний ориентир страницы (не `Status`: то живой
/// регион объявления, а не постоянная полоса).
const STATUS_BAR_ROLE: Role = Role::ContentInfo;
/// Роль боковой панели — ориентир, дополняющий основную область. Навигационную
/// семантику несёт список внутри, а не панель целиком.
const SIDE_PANEL_ROLE: Role = Role::Complementary;

/// Ширина боковой панели при известной доступной ширине: заданная, но не
/// шире доступной и не отрицательная. Без доступной ширины — заданная как есть.
pub fn side_panel_width(requested: f32, available: Option<f32>) -> f32 {
    let requested = requested.max(0.0);
    match available {
        Some(available) => requested.min(available.max(0.0)),
        None => requested,
    }
}

/// Полезная ширина полосы при заданной ширине окна: окно минус поля по бокам,
/// не меньше нуля. Нужна, например, чтобы передать ширину внутрь слота
/// (полный сегмент в шапке), когда вся доступная ширина известна вызывающему.
pub fn bar_inner_width(available: f32) -> f32 {
    (available - 2.0 * sizes::BAR_PAD_X).max(0.0)
}

/// Неподвижный слот: свою ширину не отдаёт при сужении (глобальные действия,
/// кнопка консоли). Обёртка без `id` и роли — декоративный контейнер,
/// семантику несут элементы внутри.
fn fixed_slot(element: AnyElement) -> Div {
    div().flex_none().flex().flex_row().items_center().child(element)
}

/// Гибкий слот: уступает ширину первым при сужении окна. Пустой гибкий слот —
/// распорка: раздвигает соседей к краям.
fn flex_slot(element: Option<AnyElement>) -> Div {
    let mut slot = div().flex_1().min_w(sizes::px(0.0)).flex().flex_row().items_center().overflow_hidden();
    if let Some(element) = element {
        slot = slot.child(element);
    }
    slot
}

/// Шапка окна высотой 56: `surface`, нижняя рамка `border`, поля 16 по бокам,
/// слоты одной строкой по центру (см. шапку модуля). Рендер — через
/// [`RenderOnce`], как принято в GPUI 0.3.
#[derive(gpui::IntoElement)]
pub struct TopBar {
    landmark: Landmark,
    palette: Palette,
    leading: Option<AnyElement>,
    center: Option<AnyElement>,
    trailing: Option<AnyElement>,
    available_width: Option<f32>,
}

impl TopBar {
    /// Шапка: `id` ориентира и имя для диктора — обязательны. Палитра —
    /// обязательный аргумент конструктора, как у остальных компонентов набора.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> TopBar {
        TopBar {
            landmark: Landmark::new(id, name),
            palette,
            leading: None,
            center: None,
            trailing: None,
            available_width: None,
        }
    }

    /// Левый слот: знак и название, переключатель разделов. Не сжимается.
    pub fn leading<E: IntoElement>(mut self, element: E) -> TopBar {
        self.leading = Some(element.into_any_element());
        self
    }

    /// Средний слот: поиск и прочее, что может уступить ширину при сужении.
    /// Занимает всё свободное место между левым и правым слотами.
    pub fn center<E: IntoElement>(mut self, element: E) -> TopBar {
        self.center = Some(element.into_any_element());
        self
    }

    /// Правый слот: глобальные действия. Не сжимается и не прячется.
    pub fn trailing<E: IntoElement>(mut self, element: E) -> TopBar {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Доступная ширина окна, px: при заданной ширине шапка ровно такая,
    /// иначе — на всю ширину родителя. Нужна, только если вызывающему ширина
    /// известна явно (у `RenderOnce` её у родителя не спросить).
    pub fn available_width(mut self, width: f32) -> TopBar {
        self.available_width = Some(width.max(0.0));
        self
    }
}

impl RenderOnce for TopBar {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let mut bar = div()
            .id(self.landmark.id.clone())
            .role(TOP_BAR_ROLE)
            .aria_label(self.landmark.name.clone())
            .h(sizes::px(sizes::TOP_BAR_H))
            .flex_none()
            .px(sizes::px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .gap(sizes::px(sizes::GAP_X))
            .bg(col(palette.surface))
            .border_b_1()
            .border_color(col(palette.border));
        bar = match self.available_width {
            Some(width) => bar.w(sizes::px(width)),
            None => bar.w_full(),
        };
        if let Some(leading) = self.leading {
            bar = bar.child(fixed_slot(leading));
        }
        bar = bar.child(flex_slot(self.center)).child(fixed_slot_opt(self.trailing));
        bar.into_any_element()
    }
}

/// Правый слот шапки как опция: без содержимого — пустой неподвижный слот
/// нулевой ширины (распорка между средним слотом и краем не появляется).
fn fixed_slot_opt(element: Option<AnyElement>) -> Div {
    match element {
        Some(element) => fixed_slot(element),
        None => div().flex_none(),
    }
}

/// Строка состояния высотой 38: `surface`, верхняя рамка `border`, поля 16 по
/// бокам, `leading` слева и `trailing` справа одной строкой по центру.
/// Высоту не меняет и не прячется (`docs/STYLE.md` §6).
#[derive(gpui::IntoElement)]
pub struct StatusBar {
    landmark: Landmark,
    palette: Palette,
    leading: Option<AnyElement>,
    trailing: Option<AnyElement>,
    available_width: Option<f32>,
}

impl StatusBar {
    /// Строка состояния: `id` ориентира и имя для диктора — обязательны.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> StatusBar {
        StatusBar { landmark: Landmark::new(id, name), palette, leading: None, trailing: None, available_width: None }
    }

    /// Левый слот: ход работы, подсказка. Это гибкий слот строки: при сужении
    /// он уступает место правому, но из дерева и из цикла Tab не выпадает.
    pub fn leading<E: IntoElement>(mut self, element: E) -> StatusBar {
        self.leading = Some(element.into_any_element());
        self
    }

    /// Правый слот: чипы запущенного, кнопка консоли. Не сжимается.
    pub fn trailing<E: IntoElement>(mut self, element: E) -> StatusBar {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Доступная ширина окна, px; при заданной — строка ровно такая, иначе на
    /// всю ширину родителя (см. [`TopBar::available_width`]).
    pub fn available_width(mut self, width: f32) -> StatusBar {
        self.available_width = Some(width.max(0.0));
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let mut bar = div()
            .id(self.landmark.id.clone())
            .role(STATUS_BAR_ROLE)
            .aria_label(self.landmark.name.clone())
            .h(sizes::px(sizes::STATUS_BAR_H))
            .flex_none()
            .px(sizes::px(sizes::BAR_PAD_X))
            .flex()
            .flex_row()
            .items_center()
            .gap(sizes::px(sizes::GAP_X))
            .bg(col(palette.surface))
            .border_t_1()
            .border_color(col(palette.border));
        bar = match self.available_width {
            Some(width) => bar.w(sizes::px(width)),
            None => bar.w_full(),
        };
        bar.child(flex_slot(self.leading)).child(fixed_slot_opt(self.trailing)).into_any_element()
    }
}

/// Боковая панель: `surface`, поля 10 × 14, ширина по умолчанию 260
/// ([`sizes::SIDE_PANEL_W`]). Один вертикальный слот `content` на всю высоту.
#[derive(gpui::IntoElement)]
pub struct SidePanel {
    landmark: Landmark,
    palette: Palette,
    width: f32,
    available_width: Option<f32>,
    content: Option<AnyElement>,
}

impl SidePanel {
    /// Боковая панель: `id` ориентира и имя для диктора — обязательны.
    /// Ширина по умолчанию — [`sizes::SIDE_PANEL_W`] (260).
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> SidePanel {
        SidePanel {
            landmark: Landmark::new(id, name),
            palette,
            width: sizes::SIDE_PANEL_W,
            available_width: None,
            content: None,
        }
    }

    /// Заданная ширина панели, px (отрицательная — ноль). При известной
    /// доступной ширине панель всё равно не шире неё ([`side_panel_width`]).
    pub fn width(mut self, width: f32) -> SidePanel {
        self.width = width.max(0.0);
        self
    }

    /// Доступная ширина окна, px: панель ужимается до неё при сужении, чтобы
    /// не выдавливать основную область за край. Без неё — заданная ширина.
    pub fn available_width(mut self, width: f32) -> SidePanel {
        self.available_width = Some(width.max(0.0));
        self
    }

    /// Содержимое панели целиком: список, навигация, фильтры. Прокрутку
    /// внутри ставит вызывающий при необходимости.
    pub fn content<E: IntoElement>(mut self, element: E) -> SidePanel {
        self.content = Some(element.into_any_element());
        self
    }

    /// Итоговая ширина панели с учётом заданной и доступной — та же функция,
    /// что зовёт рендер: её и проверяет тест сужения на числа, а не глазами.
    fn effective_width(&self) -> f32 {
        side_panel_width(self.width, self.available_width)
    }
}

impl RenderOnce for SidePanel {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let width = self.effective_width();
        let mut inner = div().flex_1().min_w(sizes::px(0.0)).min_h(sizes::px(0.0)).w_full().overflow_hidden();
        if let Some(content) = self.content {
            inner = inner.child(content);
        }
        div()
            .id(self.landmark.id.clone())
            .role(SIDE_PANEL_ROLE)
            .aria_label(self.landmark.name.clone())
            .w(sizes::px(width))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .px(sizes::px(sizes::SIDE_PAD_X))
            .py(sizes::px(sizes::SIDE_PAD_Y))
            .bg(col(palette.surface))
            .child(inner)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    /// Светлая палитра: если бы конструктор подставил свою тему вместо
    /// переданной, тесты ниже увидели бы тёмную.
    fn palette() -> Palette {
        Palette::new(false, Accent::default())
    }

    fn contrast(a: gpui::Rgba, b: gpui::Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: gpui::Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Числа каркаса — из таблиц набора (`docs/STYLE.md` §4.2–4.3), а не свои:
    /// 56 / 38 / 260 и поля 16 у баров, 10 × 14 у панели.
    #[test]
    #[allow(clippy::assertions_on_constants)] // числа закрепляет именно этот тест
    fn frame_numbers_match_the_kit() {
        assert_eq!(sizes::TOP_BAR_H, 56.0);
        assert_eq!(sizes::STATUS_BAR_H, 38.0);
        assert_eq!(sizes::SIDE_PANEL_W, 260.0);
        assert_eq!(sizes::BAR_PAD_X, 16.0);
        assert_eq!(sizes::SIDE_PAD_X, 10.0);
        assert_eq!(sizes::SIDE_PAD_Y, 14.0);
        let panel = SidePanel::new(palette(), "panel", "Панель");
        assert_eq!(panel.width, sizes::SIDE_PANEL_W, "панель по умолчанию шириной набора");
        assert_eq!(panel.effective_width(), 260.0);
    }

    /// Роли ориентиров: шапка — banner, строка состояния — contentinfo,
    /// боковая панель — complementary; все три есть в GPUI 0.3.0.
    #[test]
    fn landmark_roles_are_the_aria_landmarks() {
        assert_eq!(TOP_BAR_ROLE, Role::Banner);
        assert_eq!(STATUS_BAR_ROLE, Role::ContentInfo);
        assert_eq!(SIDE_PANEL_ROLE, Role::Complementary);
    }

    /// Имя и `id` — обязательные аргументы конструктора и хранятся как есть;
    /// палитра — переданная, запасной темы нет.
    #[test]
    fn constructors_keep_id_name_and_passed_palette() {
        let bar = TopBar::new(palette(), "main-top-bar", "Шапка окна");
        assert_eq!(bar.landmark.id, ElementId::from("main-top-bar"));
        assert_eq!(&*bar.landmark.name, "Шапка окна");
        assert!(!bar.palette.dark, "палитра конструктора — переданная светлая");
        let status = StatusBar::new(palette(), "main-status", "Строка состояния");
        assert_eq!(status.landmark.id, ElementId::from("main-status"));
        let panel = SidePanel::new(Palette::new(true, Accent::default()), "panel", "Проекты");
        assert!(panel.palette.dark, "палитра конструктора — переданная тёмная");
    }

    /// Пустое имя ориентира не собирается вовсе — у каждой полосы.
    #[test]
    #[should_panic(expected = "без имени для диктора")]
    fn top_bar_without_a_name_is_rejected() {
        let _ = TopBar::new(palette(), "main-top-bar", "");
    }

    #[test]
    #[should_panic(expected = "без имени для диктора")]
    fn status_bar_without_a_name_is_rejected() {
        let _ = StatusBar::new(palette(), "main-status", "");
    }

    #[test]
    #[should_panic(expected = "без имени для диктора")]
    fn side_panel_without_a_name_is_rejected() {
        let _ = SidePanel::new(palette(), "panel", "");
    }

    /// Слоты: по умолчанию пусто, билдер кладёт элемент, повторная установка
    /// заменяет прежний — содержимое не накапливается молча.
    #[test]
    fn slots_store_the_given_content() {
        let bar = TopBar::new(palette(), "bar", "Шапка");
        assert!(bar.leading.is_none() && bar.center.is_none() && bar.trailing.is_none());
        let bar = bar.leading(div()).center(div()).trailing(div());
        assert!(bar.leading.is_some() && bar.center.is_some() && bar.trailing.is_some());
        let bar = bar.center(div());
        assert!(bar.center.is_some(), "повторная установка слота заменяет содержимое");

        let status = StatusBar::new(palette(), "status", "Строка").leading(div()).trailing(div());
        assert!(status.leading.is_some() && status.trailing.is_some());

        let panel = SidePanel::new(palette(), "panel", "Панель");
        assert!(panel.content.is_none());
        let panel = panel.content(div());
        assert!(panel.content.is_some());
    }

    /// Сужение боковой панели: шире доступной не становится, уже доступной
    /// не растёт, отрицательное — ноль, без доступной — заданная ширина.
    #[test]
    fn side_panel_width_clamps_to_available() {
        assert_eq!(side_panel_width(260.0, None), 260.0);
        assert_eq!(side_panel_width(260.0, Some(1040.0)), 260.0);
        assert_eq!(side_panel_width(260.0, Some(260.0)), 260.0);
        assert_eq!(side_panel_width(260.0, Some(200.0)), 200.0);
        assert_eq!(side_panel_width(260.0, Some(0.0)), 0.0);
        assert_eq!(side_panel_width(260.0, Some(-10.0)), 0.0);
        assert_eq!(side_panel_width(-5.0, None), 0.0);
        assert_eq!(side_panel_width(300.0, Some(260.0)), 260.0, "своя ширина тоже ужимается");
    }

    /// Билдеры ширины клампят отрицательное в ноль, а рендерная итоговая
    /// ширина панели — та же функция, что проверена выше.
    #[test]
    fn width_builders_clamp_and_panel_uses_the_clamp() {
        let panel = SidePanel::new(palette(), "panel", "Панель").width(-1.0).available_width(200.0);
        assert_eq!(panel.width, 0.0);
        assert_eq!(panel.effective_width(), 0.0);
        let panel = SidePanel::new(palette(), "panel", "Панель").width(300.0).available_width(200.0);
        assert_eq!(panel.effective_width(), 200.0);
        let bar = TopBar::new(palette(), "bar", "Шапка").available_width(-1.0);
        assert_eq!(bar.available_width, Some(0.0));
        let status = StatusBar::new(palette(), "status", "Строка");
        assert_eq!(status.available_width, None, "без заданной ширины бары на всю ширину родителя");
    }

    /// Полезная ширина бара: окно минус поля по 16 с обеих сторон, не ниже нуля.
    #[test]
    fn bar_inner_width_subtracts_the_bar_padding() {
        assert_eq!(bar_inner_width(1040.0), 1008.0);
        assert_eq!(bar_inner_width(1440.0), 1408.0);
        assert_eq!(bar_inner_width(32.0), 0.0);
        assert_eq!(bar_inner_width(10.0), 0.0);
        assert_eq!(bar_inner_width(-5.0), 0.0);
    }

    /// Фон полос — `surface` из палитры, непрозрачный в обеих темах: основной
    /// текст и вторичный (weak) на нём держат 4.5:1 при всех акцентах, как
    /// пары «подпись на панели» в `palette`.
    #[test]
    fn text_reads_on_the_frame_surface() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                assert_eq!(p.surface.a, 1.0, "surface непрозрачна / dark {dark}");
                for (what, fg) in [("текст", p.text), ("подпись", p.weak)] {
                    let ratio = contrast(fg, p.surface);
                    assert!(ratio >= 4.5, "{what} на surface / {} / dark {dark}: {ratio:.2}:1", accent.name);
                }
            }
        }
    }
}
