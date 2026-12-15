//! Каркас окна: шапка ([`TopBar`]), строка состояния ([`StatusBar`]) и боковая
//! панель ([`SidePanel`]) — аналоги `top_bar`, `status_bar` и `side_panel` в
//! `anvil-ui` (`crates/anvil-ui/src/chrome.rs`), плюс перенесённые тем же
//! изменением знак программы ([`AppMark`]), бренд ([`Brand`]), диалог
//! «О программе» ([`About`], [`AppInfo`], [`AboutAction`]) и общие настройки
//! семьи ([`CommonSettings`], [`CommonSettingsSection`], [`SettingRow`]) —
//! `app_mark`/`brand`/`about`/`common_settings`/`setting_row` исходника,
//! строки 62–271 в новой нумерации источника. Диалог как таковой здесь не
//! дублируется: «О программе» собирается поверх готового [`Dialog`](crate::dialog::Dialog).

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
use gpui::{AnyElement, Context, Div, ElementId, FocusHandle, Role, SharedString, Window, div};

use crate::buttons::Button;
use crate::choice::{Segmented, SegmentedOption};
use crate::dialog::{Dialog, DialogState};
use crate::icons::Icon;
use crate::lang::{Lang, system_language, tr};
use crate::palette::{Accent, AccentChoice, Palette};
use crate::sizes;
use crate::switch::Switch;
use crate::text::{Note, SectionLabel};
use crate::types::ThemeChoice;
use crate::typography::{BODY, NOTE, Role as TextRole, SMALL};

/// Высота шапки и строки состояния — имена egui-набора (`chrome::TOP_BAR` /
/// `chrome::STATUS_BAR`): алиасы [`sizes::TOP_BAR_H`]/[`sizes::STATUS_BAR_H`],
/// своего значения не заводят.
pub const TOP_BAR: f32 = sizes::TOP_BAR_H;
/// См. [`TOP_BAR`].
pub const STATUS_BAR: f32 = sizes::STATUS_BAR_H;

/// Цвет фона окна `[r, g, b, a]` (f32-каналы как есть) — аналог
/// `clear_color(visuals, accent)` в `anvil-ui`: там цвет собирался из
/// `Palette::new(dark, accent).bg`; здесь палитру передаёт вызывающий, а
/// [`clear_color_of`] берёт её приложение/окно целиком.
pub fn clear_color(palette: &Palette) -> [f32; 4] {
    [palette.bg.r, palette.bg.g, palette.bg.b, palette.bg.a]
}

/// Фон окна сейчас для окна — аналог `clear_color_of(ctx)` в `anvil-ui`:
/// `bg` палитры сейчас ([`Palette::of`], подмена старше настроек).
pub fn clear_color_of(cx: &gpui::App, window: &Window) -> [f32; 4] {
    clear_color(&Palette::of(cx, window))
}

/// Фон окна сейчас без окна ([`Palette::of_ctx`]).
pub fn clear_color_in(cx: &gpui::App) -> [f32; 4] {
    clear_color(&Palette::of_ctx(cx))
}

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

// ─── Знак программы и бренд ───────────────────────────────────────────────────

/// Доля стороны знака в радиусе скругления (`size * 0.25` в `app_mark`).
const APP_MARK_RADIUS_FRACTION: f32 = 0.25;
/// Доля стороны, на которую знак утоплен с каждой стороны (`rect.shrink(size * 0.21)`).
const APP_MARK_INSET_FRACTION: f32 = 0.21;

/// Радиус скругления знака программы заданного размера.
fn app_mark_radius(size: f32) -> f32 {
    size * APP_MARK_RADIUS_FRACTION
}

/// Сторона значка внутри знака программы: размер минус утопление с двух сторон.
fn app_mark_icon_size(size: f32) -> f32 {
    size * (1.0 - 2.0 * APP_MARK_INSET_FRACTION)
}

/// Знак программы: квадрат акцента со значком — `app_mark` из `anvil-ui`.
/// В шапке размер 28 ([`Brand`]), в «О программе» — 56. Знак декоративен:
/// узла доступности и остановки Tab у него нет, смысл несут название рядом
/// ([`Brand`]) и имя вызывающего ориентира ([`TopBar`]).
#[derive(gpui::IntoElement)]
pub struct AppMark {
    palette: Palette,
    icon: Icon,
    size: f32,
}

impl AppMark {
    /// Знак: палитра обязательна, как у остальных компонентов набора; размер —
    /// сторона квадрата в px (отрицательный — ноль, не NaN: знак обязан собраться).
    pub fn new(palette: Palette, icon: Icon, size: f32) -> AppMark {
        assert!(size.is_finite(), "размер знака программы {size}");
        AppMark { palette, icon, size: size.max(0.0) }
    }
}

impl RenderOnce for AppMark {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .w(sizes::px(self.size))
            .h(sizes::px(self.size))
            .rounded(sizes::px(app_mark_radius(self.size)))
            .bg(col(palette.accent))
            .child(self.icon.element(sizes::px(app_mark_icon_size(self.size)), col(palette.on_accent)))
    }
}

/// Знак и название в шапке — `brand` из `anvil-ui`: знак 28, название
/// полужирным 16 через 2 px после него. Название ставит вызывающий (имя
/// программы не переводится словарём набора).
#[derive(gpui::IntoElement)]
pub struct Brand {
    palette: Palette,
    icon: Icon,
    name: SharedString,
}

impl Brand {
    /// Бренд: палитра, значок и название программы обязательны.
    pub fn new(palette: Palette, icon: Icon, name: impl Into<SharedString>) -> Brand {
        Brand { palette, icon, name: name.into() }
    }
}

impl RenderOnce for Brand {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let role = TextRole::semibold(16.0);
        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(sizes::px(2.0))
            .child(AppMark::new(palette, self.icon, 28.0))
            .child(div().font(role.font()).text_size(role.size_px()).text_color(col(palette.text)).child(self.name))
    }
}

// ─── Диалог «О программе» ─────────────────────────────────────────────────────

/// Что показать в «О программе».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppInfo {
    pub name: &'static str,
    pub icon: Icon,
    /// Обычно `env!("CARGO_PKG_VERSION")`.
    pub version: &'static str,
    /// Одна строка о том, что делает программа.
    pub tagline: &'static str,
    /// Обычно `env!("CARGO_PKG_REPOSITORY")`; пусто — ссылки нет.
    pub repository: &'static str,
}

/// Что пользователь сделал в «О программе».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AboutAction {
    CheckUpdates,
}

/// Окно «О программе» — `about` из `anvil-ui` поверх готового
/// [`Dialog`](crate::dialog::Dialog): ширина 400, знак 56 по центру, название
/// полужирным 20, версия 13 `weak`, строка о программе, кнопка проверки
/// обновлений, строка состояния обновлений (`anvil-update`, если есть),
/// ссылка на исходный код и строка «Часть семьи Anvil» 12 `faint`.
/// Закрытие (крестик, Esc, щелчок мимо) и возврат фокуса держит диалог.
///
/// Значок у кнопки проверки обновлений в egui-наборе есть (`Icon::Refresh`);
/// у GPUI-[`Button`] слота значка нет, поэтому кнопка текстовая — осознанная
/// разница переноса, опубликованный компонент кнопок ради неё не трогаем.
#[derive(gpui::IntoElement)]
pub struct About {
    palette: Palette,
    lang: Lang,
    info: AppInfo,
    status: Option<SharedString>,
    dialog: Dialog,
    check: Option<Button>,
    check_focus: Option<FocusHandle>,
}

impl About {
    /// «О программе»: палитра, язык словаря набора и сведения о программе
    /// обязательны. Состояние диалога, ручки фокуса и обработчики — цепочкой.
    pub fn new(palette: Palette, lang: Lang, info: AppInfo) -> About {
        About {
            palette,
            lang,
            info,
            status: None,
            dialog: Dialog::new(palette, lang, "anvil-about", tr(lang, "О программе"), 400.0),
            check: None,
            check_focus: None,
        }
    }

    /// Состояние диалога из вида программы (одно на диалог, между кадрами).
    pub fn state(mut self, state: DialogState) -> About {
        self.dialog = self.dialog.state(state);
        self
    }

    /// Строка о состоянии обновлений от `anvil-update`, если есть.
    pub fn status(mut self, status: impl Into<SharedString>) -> About {
        self.status = Some(status.into());
        self
    }

    /// Ручка фокуса крестика ([`crate::a11y::tab_stop_handle`]).
    pub fn focus_close(mut self, focus: FocusHandle) -> About {
        self.dialog = self.dialog.focus_close(focus);
        self
    }

    /// Ручка фокуса кнопки проверки обновлений: с ней кнопка — остановка Tab
    /// внутри диалога; без неё кликабельна только мышью.
    pub fn focus_check(mut self, focus: FocusHandle) -> About {
        self.check_focus = Some(focus);
        self
    }

    /// Закрытие крестиком, Esc и щелчком мимо — обработчик вида программы.
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> About
    where
        V: 'static,
    {
        self.dialog = self.dialog.on_close(cx, handler);
        self
    }

    /// Нажатие «Проверить обновления» — обработчик вида программы
    /// (решение [`AboutAction::CheckUpdates`] принимает он, диалог закрывает
    /// или оставляет сам).
    pub fn on_check_updates<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> About
    where
        V: 'static,
    {
        let palette = self.palette;
        let lang = self.lang;
        self.check = Some(
            Button::secondary(palette, "anvil-about-check-updates", tr(lang, "Проверить обновления"))
                .on_click(cx, handler),
        );
        self
    }
}

impl RenderOnce for About {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let lang = self.lang;
        let info = self.info;

        let mut body = div().flex().flex_col().items_center().w_full();
        body = body.child(div().h(sizes::px(8.0)));
        body = body.child(AppMark::new(palette, info.icon, 56.0));
        body = body.child(div().h(sizes::px(10.0)));
        let name_role = TextRole::semibold(20.0);
        body = body.child(
            div().font(name_role.font()).text_size(name_role.size_px()).text_color(col(palette.text)).child(info.name),
        );
        body = body.child(
            div()
                .font(NOTE.font())
                .text_size(NOTE.size_px())
                .text_color(col(palette.weak))
                .child(SharedString::from(format!("{} {}", tr(lang, "Версия"), info.version))),
        );
        body = body.child(div().h(sizes::px(6.0)));
        body = body
            .child(div().font(BODY.font()).text_size(BODY.size_px()).text_color(col(palette.text)).child(info.tagline));
        body = body.child(div().h(sizes::px(12.0)));
        if let Some(mut button) = self.check {
            if let Some(handle) = &self.check_focus {
                button = button.focus(handle.clone());
            }
            body = body.child(button);
        }
        if let Some(status) = self.status {
            body = body.child(div().h(sizes::px(4.0)));
            body = body
                .child(div().font(NOTE.font()).text_size(NOTE.size_px()).text_color(col(palette.weak)).child(status));
        }
        body = body.child(div().h(sizes::px(10.0)));
        if !info.repository.is_empty() {
            let url: &'static str = info.repository;
            body = body.child(
                div()
                    .id("anvil-about-source")
                    .role(Role::Link)
                    .aria_label(tr(lang, "Исходный код").to_owned())
                    .cursor_pointer()
                    .font(NOTE.font())
                    .text_size(NOTE.size_px())
                    .text_color(col(palette.accent_text))
                    .child(tr(lang, "Исходный код"))
                    .on_click(move |_event, _window, cx| cx.open_url(url)),
            );
        }
        body = body.child(
            div()
                .font(SMALL.font())
                .text_size(SMALL.size_px())
                .text_color(col(palette.faint))
                .child(tr(lang, "Часть семьи Anvil")),
        );

        let mut dialog = self.dialog.child(body);
        if let Some(handle) = &self.check_focus {
            dialog = dialog.focus_cycle([handle.clone()]);
        }
        dialog
    }
}

// ─── Общие настройки ──────────────────────────────────────────────────────────

/// Настройки, одинаковые у всех программ семьи. Программа хранит их у себя.
///
/// Поля темы, языка и акцента — те же типы, что в настройках запуска набора
/// (`KitSettings` ветки `gpui/bootstrap`: [`ThemeChoice`], [`Lang`],
/// [`AccentChoice`]), поэтому тройка вида передаётся туда как есть, а палитру
/// по этим настройкам даёт [`CommonSettings::palette`]. Сам bootstrap здесь
/// не дублируется: ни глобального состояния, ни запуска окна у этого типа нет —
/// применить настройки к окну/приложению зовёт программа
/// (`palette`/`palette_in` выше — чистый выбор цветов, без побочных действий).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct CommonSettings {
    pub theme: ThemeChoice,
    pub language: Lang,
    pub accent: AccentChoice,
    pub check_updates: bool,
    pub prerelease: bool,
    /// Версия, которую пользователь пропустил: авто-проверка её больше не предлагает.
    pub skip_version: Option<String>,
}

impl Default for CommonSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::System,
            language: system_language(),
            accent: AccentChoice::Blue,
            check_updates: true,
            prerelease: false,
            skip_version: None,
        }
    }
}

impl CommonSettings {
    /// Акцент набора по выбору настроек (константа палитры).
    pub fn accent_value(&self) -> Accent {
        self.accent.accent()
    }

    /// Тёмная ли тема по этим настройкам: явный выбор старше системного
    /// значения, которое передаёт вызывающий.
    pub fn is_dark(&self, system_dark: bool) -> bool {
        self.theme.is_dark(system_dark)
    }

    /// Палитра для явно заданной темы и акцента настроек.
    pub fn palette_dark(&self, dark: bool) -> Palette {
        Palette::new(dark, self.accent_value())
    }

    /// Палитра по этим настройкам для окна: то, что рендер вида передаёт
    /// компонентам набора (аналог `apply` в egui-наборе: там тема и язык
    /// ставились в контекст, в GPUI палитру и язык вид читает из настроек сам).
    pub fn palette(&self, window: &Window) -> Palette {
        self.palette_dark(self.theme.is_dark_in_window(window))
    }

    /// Палитра по этим настройкам в приложении (без окна; системную тему
    /// спрашивает у платформы — в рендере дешевле [`palette`](Self::palette)).
    pub fn palette_in(&self, cx: &gpui::App) -> Palette {
        self.palette_dark(self.theme.is_dark_in(cx))
    }
}

/// Строка настройки: подпись слева, управление справа — `setting_row` из
/// `anvil-ui`. Высота строки — хотя бы 36 (высота управления в наборе), подпись
/// основным текстом; длинная подпись ужимается многоточием, управление —
/// соседним слотом — свою ширину не отдаёт.
#[derive(gpui::IntoElement)]
pub struct SettingRow {
    palette: Palette,
    label: SharedString,
    control: Option<AnyElement>,
}

impl SettingRow {
    /// Строка настройки: палитра и подпись обязательны.
    pub fn new(palette: Palette, label: impl Into<SharedString>) -> SettingRow {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "строка настройки без подписи");
        SettingRow { palette, label, control: None }
    }

    /// Управление справа: сегмент, переключатель или свой элемент набора.
    pub fn child(mut self, control: impl IntoElement) -> SettingRow {
        self.control = Some(control.into_any_element());
        self
    }
}

impl RenderOnce for SettingRow {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let mut row = div()
            .w_full()
            .min_h(sizes::px(sizes::CONTROL_H))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(sizes::px(sizes::GAP_X))
            .child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .font(BODY.font())
                    .text_size(BODY.size_px())
                    .text_color(col(palette.text))
                    .child(self.label),
            );
        if let Some(control) = self.control {
            row = row.child(div().flex_none().flex().flex_row().items_center().child(control));
        }
        row
    }
}

/// Раздел общих настроек — `common_settings` из `anvil-ui` элементом набора:
/// «Оформление» (тема, язык, акцент сегментами), «Обновления» (два
/// переключателя и пояснение). Компонент контролируемый, как принято в наборе:
/// значение хранит вид программы в [`CommonSettings`], обработчики только
/// сообщают новое значение; сохраняет и применяет настройки программа
/// (в egui-наборе это делала сама функция — в GPUI вида с доступом к окну
/// внутри `RenderOnce` нет).
#[derive(gpui::IntoElement)]
pub struct CommonSettingsSection {
    palette: Palette,
    lang: Lang,
    settings: CommonSettings,
    theme_segment: Option<Segmented<ThemeChoice>>,
    language_segment: Option<Segmented<Lang>>,
    accent_segment: Option<Segmented<AccentChoice>>,
    updates_switch: Option<Switch>,
    prerelease_switch: Option<Switch>,
    theme_focus: Vec<FocusHandle>,
    language_focus: Vec<FocusHandle>,
    accent_focus: Vec<FocusHandle>,
    updates_focus: Option<FocusHandle>,
    prerelease_focus: Option<FocusHandle>,
}

impl CommonSettingsSection {
    /// Раздел: палитра, язык словаря и текущие настройки обязательны.
    /// Ручки фокуса и обработчики — цепочкой; без обработчика управление
    /// рисуется, но не действует.
    pub fn new(palette: Palette, lang: Lang, settings: CommonSettings) -> CommonSettingsSection {
        CommonSettingsSection {
            palette,
            lang,
            settings,
            theme_segment: None,
            language_segment: None,
            accent_segment: None,
            updates_switch: None,
            prerelease_switch: None,
            theme_focus: Vec::new(),
            language_focus: Vec::new(),
            accent_focus: Vec::new(),
            updates_focus: None,
            prerelease_focus: None,
        }
    }

    /// Тройка вида настроек как в `KitSettings` bootstrap (`theme`, `language`,
    /// `accent` теми же типами): её и возвращает обработчик при сохранении.
    pub fn kit_triple(&self) -> (ThemeChoice, Lang, AccentChoice) {
        (self.settings.theme, self.settings.language, self.settings.accent)
    }

    /// Ручки фокуса сегментов темы, по числу вариантов (`tab_stop_handle`).
    pub fn focus_theme(mut self, handles: Vec<FocusHandle>) -> CommonSettingsSection {
        self.theme_focus = handles;
        self
    }

    /// Ручки фокуса сегментов языка, по числу вариантов.
    pub fn focus_language(mut self, handles: Vec<FocusHandle>) -> CommonSettingsSection {
        self.language_focus = handles;
        self
    }

    /// Ручки фокуса сегментов акцента, по числу вариантов.
    pub fn focus_accent(mut self, handles: Vec<FocusHandle>) -> CommonSettingsSection {
        self.accent_focus = handles;
        self
    }

    /// Ручка фокуса переключателя «Проверять при запуске».
    pub fn focus_check_updates(mut self, focus: FocusHandle) -> CommonSettingsSection {
        self.updates_focus = Some(focus);
        self
    }

    /// Ручка фокуса переключателя «Предлагать пред-выпуски».
    pub fn focus_prerelease(mut self, focus: FocusHandle) -> CommonSettingsSection {
        self.prerelease_focus = Some(focus);
        self
    }

    /// Выбор темы: обработчик получает новое значение ровно один раз на смену.
    pub fn on_theme<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, ThemeChoice, &mut Window, &mut Context<V>) + 'static,
    ) -> CommonSettingsSection
    where
        V: 'static,
    {
        let palette = self.palette;
        let lang = self.lang;
        self.theme_segment = Some(
            Segmented::new(
                palette,
                "anvil-common-theme",
                tr(lang, "Тема"),
                vec![
                    SegmentedOption::new(ThemeChoice::System, tr(lang, "Система")).icon(Icon::Monitor),
                    SegmentedOption::new(ThemeChoice::Light, tr(lang, "Светлая")).icon(Icon::Sun),
                    SegmentedOption::new(ThemeChoice::Dark, tr(lang, "Тёмная")).icon(Icon::Moon),
                ],
                self.settings.theme,
            )
            .on_change(cx, handler),
        );
        self
    }

    /// Выбор языка: варианты — самоназвания, как в egui-наборе.
    pub fn on_language<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, Lang, &mut Window, &mut Context<V>) + 'static,
    ) -> CommonSettingsSection
    where
        V: 'static,
    {
        let palette = self.palette;
        let lang = self.lang;
        let options: Vec<SegmentedOption<Lang>> =
            Lang::ALL.iter().map(|l| SegmentedOption::new(*l, l.native_name())).collect();
        self.language_segment = Some(
            Segmented::new(palette, "anvil-common-language", tr(lang, "Язык"), options, self.settings.language)
                .on_change(cx, handler),
        );
        self
    }

    /// Выбор акцента: варианты — шесть фирменных цветов набора по именам
    /// палитры (`Violet`, `Amber`, …), как константы `Accent::ALL`.
    pub fn on_accent<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, AccentChoice, &mut Window, &mut Context<V>) + 'static,
    ) -> CommonSettingsSection
    where
        V: 'static,
    {
        let palette = self.palette;
        let lang = self.lang;
        let options: Vec<SegmentedOption<AccentChoice>> =
            AccentChoice::ALL.iter().map(|c| SegmentedOption::new(*c, c.accent().name)).collect();
        self.accent_segment = Some(
            Segmented::new(palette, "anvil-common-accent", tr(lang, "Акцент"), options, self.settings.accent)
                .on_change(cx, handler),
        );
        self
    }

    /// Переключатель «Проверять при запуске»: обработчик получает новое значение.
    pub fn on_check_updates<V>(
        mut self,
        cx: &Context<V>,
        mut handler: impl FnMut(&mut V, bool, &mut Window, &mut Context<V>) + 'static,
    ) -> CommonSettingsSection
    where
        V: 'static,
    {
        let palette = self.palette;
        let lang = self.lang;
        let next = !self.settings.check_updates;
        self.updates_switch = Some(
            Switch::new(
                palette,
                "anvil-common-check-updates",
                tr(lang, "Проверять при запуске"),
                self.settings.check_updates,
            )
            .on_click(cx, move |view, window, cx| handler(view, next, window, cx)),
        );
        self
    }

    /// Переключатель «Предлагать пред-выпуски»: обработчик получает новое
    /// значение; выключен, пока выключена проверка обновлений (как
    /// `add_enabled_ui` в egui-наборе).
    pub fn on_prerelease<V>(
        mut self,
        cx: &Context<V>,
        mut handler: impl FnMut(&mut V, bool, &mut Window, &mut Context<V>) + 'static,
    ) -> CommonSettingsSection
    where
        V: 'static,
    {
        let palette = self.palette;
        let lang = self.lang;
        let next = !self.settings.prerelease;
        self.prerelease_switch = Some(
            Switch::new(
                palette,
                "anvil-common-prerelease",
                tr(lang, "Предлагать пред-выпуски"),
                self.settings.prerelease,
            )
            .disabled(!self.settings.check_updates)
            .on_click(cx, move |view, window, cx| handler(view, next, window, cx)),
        );
        self
    }
}

impl RenderOnce for CommonSettingsSection {
    fn render(self, _window: &mut Window, _cx: &mut gpui::App) -> impl IntoElement {
        let palette = self.palette;
        let lang = self.lang;

        let mut column = div().flex().flex_col().gap(sizes::px(sizes::GAP_Y)).w_full();
        column = column.child(SectionLabel::new(palette, "anvil-common-appearance", tr(lang, "Оформление")));
        let theme_control: AnyElement = match self.theme_segment {
            Some(segment) => segment.focus_handles(self.theme_focus.clone()).into_any_element(),
            None => div().into_any_element(),
        };
        column = column.child(SettingRow::new(palette, tr(lang, "Тема")).child(theme_control));
        let language_control: AnyElement = match self.language_segment {
            Some(segment) => segment.focus_handles(self.language_focus.clone()).into_any_element(),
            None => div().into_any_element(),
        };
        column = column.child(SettingRow::new(palette, tr(lang, "Язык")).child(language_control));
        let accent_control: AnyElement = match self.accent_segment {
            Some(segment) => segment.focus_handles(self.accent_focus.clone()).into_any_element(),
            None => div().into_any_element(),
        };
        column = column.child(SettingRow::new(palette, tr(lang, "Акцент")).child(accent_control));

        column = column.child(div().h(sizes::px(10.0)));
        column = column.child(SectionLabel::new(palette, "anvil-common-updates", tr(lang, "Обновления")));
        if let Some(mut switch) = self.updates_switch {
            if let Some(handle) = &self.updates_focus {
                switch = switch.focus(handle.clone());
            }
            column = column.child(switch);
        }
        if let Some(mut switch) = self.prerelease_switch {
            if let Some(handle) = &self.prerelease_focus {
                switch = switch.focus(handle.clone());
            }
            column = column.child(switch);
        }
        let note_text =
            tr(lang, "Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет.");
        column = column.child(Note::new(palette, "anvil-common-updates-note", note_text));
        column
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

    /// `clear_color` — `bg` палитры каналами как есть; константы полос — алиасы sizes.
    #[test]
    fn clear_color_is_palette_bg() {
        assert_eq!((TOP_BAR, STATUS_BAR), (56.0, 38.0));
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::BLUE);
            assert_eq!(clear_color(&p), [p.bg.r, p.bg.g, p.bg.b, p.bg.a], "dark {dark}");
        }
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

    // --- Знак программы, бренд и «О программе» ---

    /// Геометрия знака — числа `app_mark` из egui-набора: радиус 25 % стороны,
    /// значок утоплен на 21 % с каждой стороны; в шапке знак 28, в диалоге 56.
    #[test]
    fn app_mark_geometry_matches_anvil_ui() {
        assert_eq!(app_mark_radius(28.0), 7.0);
        assert_eq!(app_mark_radius(56.0), 14.0);
        assert!((app_mark_icon_size(56.0) - 56.0 * 0.58).abs() < 1e-3, "58 % стороны при утоплении 21 %");
        let mark = AppMark::new(palette(), Icon::Hive, 28.0);
        assert_eq!(mark.size, 28.0);
        let brand = Brand::new(palette(), Icon::Hive, "Anvil");
        assert_eq!(&*brand.name, "Anvil");
        assert_eq!(brand.icon, Icon::Hive);
    }

    /// Сведения «О программе» — те же поля, что `AppInfo` в egui-наборе.
    #[test]
    fn app_info_carries_the_about_fields() {
        let info = AppInfo {
            name: "Anvil",
            icon: Icon::Hive,
            version: "1.0.0",
            tagline: "Центр программ семьи",
            repository: "",
        };
        assert_eq!(info.name, "Anvil");
        assert_eq!(info.icon, Icon::Hive);
        assert!(info.repository.is_empty(), "пустой репозиторий — ссылки нет, как в egui");
        assert_eq!(AboutAction::CheckUpdates, AboutAction::CheckUpdates);
    }

    /// Строка настройки хранит подпись и управление; пустая подпись не собирается.
    #[test]
    fn setting_row_keeps_label_and_control() {
        let row = SettingRow::new(palette(), "Тема");
        assert_eq!(&*row.label, "Тема");
        assert!(row.control.is_none());
        let row = row.child(div());
        assert!(row.control.is_some());
    }

    #[test]
    #[should_panic(expected = "без подписи")]
    fn setting_row_without_a_label_is_rejected() {
        let _ = SettingRow::new(palette(), "");
    }

    // --- Общие настройки ---

    /// Умолчания `CommonSettings` — как в egui-наборе плюс акцент по умолчанию
    /// набора (синий, как `Accent::default` и `AccentChoice::default`).
    #[test]
    fn common_settings_defaults_match_anvil_ui_and_kit() {
        let settings = CommonSettings::default();
        assert_eq!(settings.theme, ThemeChoice::System);
        assert!(matches!(settings.language, Lang::Ru | Lang::En), "язык системы поддерживаемый");
        assert_eq!(settings.accent, AccentChoice::Blue);
        assert_eq!(settings.accent_value(), Accent::BLUE);
        assert!(settings.check_updates);
        assert!(!settings.prerelease);
        assert_eq!(settings.skip_version, None);
    }

    /// Тройка темы/языка/акцента — те же типы, что у `KitSettings` bootstrap:
    /// представление переносится в настройки запуска без преобразований.
    #[test]
    fn common_settings_triple_carries_into_kit_settings_types() {
        let settings = CommonSettings {
            theme: ThemeChoice::Dark,
            language: Lang::Ru,
            accent: AccentChoice::Violet,
            check_updates: true,
            prerelease: false,
            skip_version: Some("0.9.0".to_owned()),
        };
        let section = CommonSettingsSection::new(palette(), Lang::Ru, settings.clone());
        assert_eq!(section.kit_triple(), (ThemeChoice::Dark, Lang::Ru, AccentChoice::Violet));
        assert_eq!(section.settings, settings);
        // Явный выбор темы старше системного в обе стороны; акцент выбора — в палитре.
        assert!(settings.is_dark(false));
        assert_eq!(settings.palette_dark(true).accent, Accent::VIOLET.dark.fill);
        assert_eq!(settings.palette_dark(false).accent, Accent::VIOLET.light.fill);
        assert_eq!(settings.palette_dark(true).accent, Palette::new(true, Accent::VIOLET).accent);
    }

    /// Все шесть акцентов выбора дают свою константу палитры без потерь.
    #[test]
    fn every_accent_choice_maps_to_its_palette_accent() {
        for choice in AccentChoice::ALL {
            let settings = CommonSettings { accent: choice, ..CommonSettings::default() };
            assert_eq!(settings.accent_value(), choice.accent(), "{choice:?}");
            assert_eq!(AccentChoice::of(settings.accent_value()), Some(choice), "{choice:?}");
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn common_settings_round_trip_through_json() {
        let settings = CommonSettings {
            theme: ThemeChoice::Dark,
            language: Lang::Ru,
            accent: AccentChoice::Violet,
            check_updates: true,
            prerelease: false,
            skip_version: None,
        };
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            json,
            r#"{"theme":"dark","language":"ru","accent":"violet","check_updates":true,"prerelease":false,"skip_version":null}"#
        );
        assert_eq!(serde_json::from_str::<CommonSettings>(&json).unwrap(), settings);
        // Отсутствующие поля — умолчания (как `CommonSettings` в `anvil-ui`).
        let partial: CommonSettings = serde_json::from_str(r#"{"check_updates":false}"#).unwrap();
        assert_eq!(partial.theme, ThemeChoice::System);
        assert_eq!(partial.accent, AccentChoice::Blue);
        assert!(!partial.check_updates);
        assert_eq!(partial.skip_version, None);
    }
}
