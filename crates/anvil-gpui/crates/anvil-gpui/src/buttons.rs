//! Базовые текстовые кнопки набора: четыре вида [`Kind`], отключённое состояние,
//! обязательная доступность, видимый фокус и активация мышью, клавиатурой
//! (Enter/Space) и из дерева доступности (Invoke) без двойных срабатываний.
//!
//! Числа и цвета — те же, что у `button`/`button_sized` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md`: высота 30
//! ([`sizes::CONTROL_H`]), радиус 6 ([`sizes::RADIUS_CONTROL`]), отступы по
//! бокам 12, рамка фокуса 2 px `accent_text`, текст 14 (у главной кнопки —
//! полужирным). Кнопка-значок — [`IconButton`]; значок внутри текстовой
//! кнопки и `split_button` — следующий шаг, их здесь нет.
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1 и
//! [`crate::a11y`]: конструкторы [`Button::primary`] и им подобные принимают
//! `id` и имя для диктора обязательными аргументами, сами ставят роль кнопки,
//! имя, фокус и остановку Tab; создать узел без роли или имени нельзя.
//! Подпись на экране по умолчанию совпадает с именем, но задаётся отдельно
//! (`.label(...)`) и никогда не выводится в имя автоматически.
//!
//! Палитру и ручку фокуса передаёт вызывающий каждый кадр: палитра — обязательный
//! аргумент конструктора (без неё кнопка не собирается и тёмной подстановки нет),
//! тема приходит из
//! сущности настроек программы (`docs/GPUI-KIT.md` §3.3), а ручка фокуса
//! живёт в состоянии вида ([`crate::a11y::tab_stop_handle`]) — набор новую на
//! каждый кадр не создаёт, иначе фокус терялся бы между кадрами. Включённая
//! кнопка без ручки — ошибка в отладочной сборке (`debug_assert` в `render`).
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod buttons;
//! pub use buttons::Button;
//!
//! // в состоянии вида программы — ручка фокуса на каждую кнопку:
//! //   focus_save: FocusHandle = tab_stop_handle(cx)  // один раз, в `with`
//! // отрисовка:
//! Button::primary(palette, "save", "Сохранить")
//!     .label(tr(lang, "Сохранить"))
//!     .focus(self.focus_save.clone())
//!     .on_click(cx, |this, _window, cx| this.save(cx))
//! ```
//!
//! В списке кнопок одной строкой — составной путь: стабильный
//! [`ElementId`] (`named_usize` по индексу или `Name` из строки-ключа) и
//! владеющее локализованное имя (`String`/`SharedString` из `format!` —
//! без утечек и без выдумывания статических строк):
//!
//! ```text
//! for (index, project) in projects.iter().enumerate() {
//!     Button::secondary_at(
//!         palette,
//!         ElementId::named_usize("project-open", index),
//!         format!("Открыть {}", project.name),
//!     )
//!     .focus(focus_handles[index].clone())
//!     .on_click(cx, move |this, _window, cx| this.open(project_id, cx))
//! }
//! ```
//!
//! Семантика при этом не дублируется: роль, имя и фокус по-прежнему ставит
//! [`crate::a11y::button_semantics`], она принимает имя как `&str`, поэтому
//! владеющее имя и составной `id` проходят тем же путём, что статические.
//! `a11y.rs` для этого не меняется.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnyView, App, ClickEvent, Context, ElementId, FocusHandle, Rgba, Role, SharedString, Window, div,
};

use crate::a11y::{Semantics, button_semantics};
use crate::icons::Icon;
use crate::palette::Palette;
use crate::sizes;
use crate::types::Kind;
use crate::typography::{BODY, Role as TextRole};

/// Боковой отступ текстовой кнопки, px (как `pad = 12.0` в `anvil-ui`).
const PAD_X: f32 = 12.0;

/// Единое ядро активации: обработчик, доведённый до сигнатуры с событием клика.
/// Мышь и Enter/Space приходят одним путём: GPUI 0.3 на фокусированном элементе
/// синтезирует `ClickEvent::Keyboard` при отпускании Enter/Space (keydown+keyup
/// на том же элементе), поэтому собственный обработчик клавиш здесь не ставится —
/// иначе одно нажатие срабатывало бы дважды (проверено живым стендом).
/// Invoke из дерева доступности зовёт то же ядро напрямую.
type CoreHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

fn identity_id(identity: &Identity) -> ElementId {
    match identity {
        Identity::Static(semantics) => ElementId::from(semantics.id().unwrap_or_default()),
        Identity::Owned { id, .. } => id.clone(),
    }
}

fn identity_name(identity: &Identity) -> SharedString {
    match identity {
        Identity::Static(semantics) => SharedString::from(semantics.name().unwrap_or_default()),
        Identity::Owned { name, .. } => name.clone(),
    }
}

/// Личность кнопки: статическая пара ([`Semantics`]) или списочная —
/// составной стабильный [`ElementId`] и владеющее имя. Оба пути дальше идут
/// через одну семантику набора (`button_semantics` принимает имя как `&str`),
/// поэтому роль и имя не дублируются.
enum Identity {
    /// Одиночная кнопка экрана: статические `id` и имя.
    Static(Semantics),
    /// Строка списка: `id` по префиксу и индексу или ключу, имя — владеющее.
    Owned { id: ElementId, name: SharedString },
}

/// Текстовая кнопка. Собирается конструктором вида, подпись и обработчик
/// ставятся цепочкой; рендер — через [`RenderOnce`], как принято в GPUI 0.3.
#[derive(gpui::IntoElement)]
pub struct Button {
    identity: Identity,
    kind: Kind,
    palette: Palette,
    label: SharedString,
    disabled: bool,
    focus: Option<FocusHandle>,
    min_w: Option<f32>,
    min_h: Option<f32>,
    handler: Option<CoreHandler>,
}

impl Button {
    /// Кнопка вида `kind`: `id` узла и имя для диктора — обязательны.
    pub fn new(kind: Kind, palette: Palette, id: &'static str, name: &'static str) -> Button {
        Button::from_identity(
            Identity::Static(Semantics::interactive(id, name)),
            kind,
            palette,
            SharedString::from(name),
        )
    }

    /// Списочная кнопка вида `kind`: стабильный составной `id`
    /// ([`ElementId::named_usize`] по индексу строки или `ElementId` из
    /// строки-ключа) и владеющее имя — `String` из `format!` или
    /// [`SharedString`] как есть. Строки не утекают: имя хранится владеюще,
    /// подпись по умолчанию совпадает с ним.
    pub fn at(kind: Kind, palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Button {
        let name: SharedString = name.into();
        Button::from_identity(Identity::Owned { id, name: name.clone() }, kind, palette, name)
    }

    fn from_identity(identity: Identity, kind: Kind, palette: Palette, label: SharedString) -> Button {
        Button { identity, kind, palette, label, disabled: false, focus: None, min_w: None, min_h: None, handler: None }
    }

    /// Узел кнопки: статический `id` как есть, списочный — составной.
    fn element_id(&self) -> ElementId {
        identity_id(&self.identity)
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично,
    /// рендер передаёт его в `button_semantics` как `&str`.
    fn accessible_name(&self) -> SharedString {
        identity_name(&self.identity)
    }

    /// Главная кнопка экрана (одна на экран), заливка акцентом, полужирная.
    pub fn primary(palette: Palette, id: &'static str, name: &'static str) -> Button {
        Button::new(Kind::Primary, palette, id, name)
    }

    /// Обычная кнопка: поверхность с рамкой.
    pub fn secondary(palette: Palette, id: &'static str, name: &'static str) -> Button {
        Button::new(Kind::Secondary, palette, id, name)
    }

    /// Тихая кнопка: без фона до наведения, текст `weak`.
    pub fn ghost(palette: Palette, id: &'static str, name: &'static str) -> Button {
        Button::new(Kind::Ghost, palette, id, name)
    }

    /// Необратимое действие; всегда ведёт к подтверждению (правило вида).
    pub fn danger(palette: Palette, id: &'static str, name: &'static str) -> Button {
        Button::new(Kind::Danger, palette, id, name)
    }

    /// Главная кнопка в списке: составной `id` и владеющее имя (см. [`Button::at`]).
    pub fn primary_at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Button {
        Button::at(Kind::Primary, palette, id, name)
    }

    /// Обычная кнопка в списке: составной `id` и владеющее имя.
    pub fn secondary_at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Button {
        Button::at(Kind::Secondary, palette, id, name)
    }

    /// Тихая кнопка в списке: составной `id` и владеющее имя.
    pub fn ghost_at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Button {
        Button::at(Kind::Ghost, palette, id, name)
    }

    /// Опасная кнопка в списке: составной `id` и владеющее имя.
    pub fn danger_at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Button {
        Button::at(Kind::Danger, palette, id, name)
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора
    /// и из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> Button {
        self.label = label.into();
        self
    }

    /// Отключённая кнопка: плоская и тихая (`faint`), без фокуса, без
    /// остановки Tab, без курсора-руки и без обработчиков — мышь, клавиши и
    /// Invoke её не активируют. Узел с ролью и именем в дереве остаётся.
    pub fn disabled(mut self, disabled: bool) -> Button {
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]). Необязательна только у
    /// отключённой кнопки, которая в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> Button {
        self.focus = Some(focus);
        self
    }

    /// Наименьшая ширина, px (как `button_sized` в `anvil-ui`). В GPUI 0.3
    /// нет `min-width`, значение применяется как ширина; длинная подпись при
    /// этом обрежется контейнером, окно не раздвинется.
    pub fn min_width(mut self, px: f32) -> Button {
        self.min_w = Some(px);
        self
    }

    /// Наименьшая высота, px: ниже [`sizes::CONTROL_H`] кнопка не станет.
    pub fn min_height(mut self, px: f32) -> Button {
        self.min_h = Some(px);
        self
    }

    /// Обработчик активации: его зовут клик мыши, Enter/Space на
    /// сфокусированной кнопке и Invoke из дерева доступности — ровно один
    /// раз на нажатие. Обработчик ставится на вид вызывающего через
    /// `cx.listener` (обёртку над слабой ссылкой на вид), поэтому вид в
    /// ядро напрямую не попадает (`docs/GPUI-KIT.md` §3.2); событие ввода
    /// ему не передаётся — «мышиное» и «клавиатурное» нажатия для программы
    /// одинаковы.
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> Button
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let core = cx.listener(move |view, _event, window, cx| {
            handler.borrow_mut()(view, window, cx);
        });
        self.handler = Some(Rc::new(core));
        self
    }
}

/// Состояние кнопки для разрешения цветов. Нажатие сильнее наведения:
/// пока указатель удерживается над кнопкой, она нажата, а не «под курсором»,
/// — как `pressed` в `anvil-ui`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Hover,
    Pressed,
}

/// Цвета одного состояния кнопки. `fill = None` — прозрачный фон (тихая
/// кнопка), `border = None` — прозрачная рамка.
#[derive(Debug, Clone, Copy, PartialEq)]
struct KindStyle {
    fill: Option<Rgba>,
    border: Option<Rgba>,
    fg: Rgba,
    semibold: bool,
}

/// Умножить цветные каналы на долю, прозрачность не трогая
/// (`gamma_multiply` в `anvil-ui`, для нажатой главной и рамки Danger).
fn dim(color: Rgba, factor: f32) -> Rgba {
    Rgba { r: color.r * factor, g: color.g * factor, b: color.b * factor, a: color.a }
}

/// Плавное смешение к другому цвету (`lerp_to_gamma` у акцента под курсором).
fn lerp(color: Rgba, to: Rgba, t: f32) -> Rgba {
    Rgba {
        r: color.r + (to.r - color.r) * t,
        g: color.g + (to.g - color.g) * t,
        b: color.b + (to.b - color.b) * t,
        a: color.a + (to.a - color.a) * t,
    }
}

/// Прозрачный цвет: кнопки без фона и без рамки.
const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// Непрозрачный белый и чёрный для наведения главной кнопки.
const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

/// Сработает ли кнопка сейчас: включена и обработчик поставлен. Один
/// предикат на все каналы (клик мыши, синтезированный клик клавиатуры,
/// Invoke) — отключённая кнопка не слушает ни один.
fn fires(enabled: bool, has_handler: bool) -> bool {
    enabled && has_handler
}

/// Цвета вида в состоянии. Отключённая — одна на все виды: плоская, с тихим
/// текстом; у тихой фон остаётся прозрачным (логика `button` в `anvil-ui`).
fn resolve(kind: Kind, p: &Palette, state: State, enabled: bool) -> KindStyle {
    let semibold = kind == Kind::Primary;
    if !enabled {
        return match kind {
            Kind::Ghost => KindStyle { fill: None, border: None, fg: p.faint, semibold },
            _ => KindStyle { fill: Some(p.raised), border: Some(p.border), fg: p.faint, semibold },
        };
    }
    match kind {
        Kind::Primary => {
            let fill = match state {
                State::Pressed => dim(p.accent, 0.85),
                State::Hover => lerp(p.accent, if p.dark { WHITE } else { BLACK }, 0.08),
                State::Normal => p.accent,
            };
            KindStyle { fill: Some(fill), border: None, fg: p.on_accent, semibold }
        }
        Kind::Secondary => {
            let (fill, border) = match state {
                State::Pressed => (p.border, p.border_strong),
                State::Hover => (p.hover, p.border_strong),
                State::Normal => (p.raised, p.border),
            };
            KindStyle { fill: Some(fill), border: Some(border), fg: p.text, semibold }
        }
        Kind::Ghost => {
            let (fill, fg) = match state {
                State::Pressed => (Some(p.border), p.text),
                State::Hover => (Some(p.hover), p.text),
                State::Normal => (None, p.weak),
            };
            KindStyle { fill, border: None, fg, semibold }
        }
        Kind::Danger => {
            // Заливка непрозрачная и под курсором не меняется — меняется рамка:
            // иначе красный текст теряет контраст в светлой теме.
            let border = match state {
                State::Normal => dim(p.danger, 0.5),
                State::Hover | State::Pressed => p.danger,
            };
            KindStyle { fill: Some(p.badge_fill(p.danger)), border: Some(border), fg: p.danger, semibold }
        }
    }
}

/// Цвет GPUI из канала палитры (как `col` в примере окна).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

impl RenderOnce for Button {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.disabled || self.focus.is_some(),
            "кнопка {} без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))",
            self.element_id()
        );
        let palette = self.palette;
        let enabled = !self.disabled;
        let base = resolve(self.kind, &palette, State::Normal, enabled);
        let role: TextRole = if base.semibold { TextRole::semibold(BODY.size) } else { BODY };

        let id = self.element_id();
        let name = self.accessible_name();
        debug_assert!(!name.is_empty(), "кнопка без имени для диктора");
        let mut element = div().id(id);
        element = match (&self.focus, enabled) {
            (Some(focus), true) => button_semantics(element, &name, focus),
            // Отключённая (или без ручки в релизе): роль и имя остаются,
            // фокуса и остановки Tab нет — в цикл кнопка не попадает.
            _ => element.role(Role::Button).aria_label(name.clone()),
        };

        let height = sizes::CONTROL_H.max(self.min_h.unwrap_or(0.0));
        element = element
            .h(sizes::px(height))
            .px(sizes::px(PAD_X))
            .flex()
            .items_center()
            .justify_center()
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .border_1()
            .border_color(col(base.border.unwrap_or(TRANSPARENT)))
            .font(role.font())
            .text_size(role.size_px())
            .text_color(col(base.fg))
            .child(self.label.clone());
        if let Some(fill) = base.fill {
            element = element.bg(col(fill));
        }
        if let Some(min_w) = self.min_w {
            element = element.w(sizes::px(min_w));
        }

        if enabled {
            let hovered = resolve(self.kind, &palette, State::Hover, true);
            let pressed = resolve(self.kind, &palette, State::Pressed, true);
            element = element
                .cursor_pointer()
                .hover(move |style| {
                    let style = match hovered.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(hovered.border.unwrap_or(TRANSPARENT))).text_color(col(hovered.fg))
                })
                .active(move |style| {
                    let style = match pressed.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(pressed.border.unwrap_or(TRANSPARENT))).text_color(col(pressed.fg))
                })
                .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
        }

        if fires(enabled, self.handler.is_some()) {
            // `fires` гарантирует обработчик; все три канала зовут одно ядро.
            let handler = self.handler.clone().expect("fires без обработчика не срабатывает");
            let on_click = Rc::clone(&handler);
            // Мышь и клавиатура — один клик: GPUI сам синтезирует ClickEvent::Keyboard
            // на отпускании Enter/Space на сфокусированном элементе (keydown+keyup).
            element = element.on_click(move |event, window, cx| on_click(event, window, cx));
            element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                handler(&ClickEvent::default(), window, cx);
            });
        }

        element
    }
}

/// Подсказка кнопки-значка: имя для диктора — её же подсказка по умолчанию
/// (`docs/STYLE.md`: «только с подсказкой (`hint`): она же имя для диктора»),
/// переопределяется `.tooltip(...)`. Вид маленький и глупый: всплывающий слой
/// (`popup` + `border_strong`, радиус карточки), палитру несёт с собой.
struct HintView {
    text: SharedString,
    palette: Palette,
}

impl Render for HintView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(col(self.palette.popup))
            .shadow(vec![self.palette.popup_shadow()])
            .border_1()
            .border_color(col(self.palette.border_strong))
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .px(sizes::px(sizes::GAP_X))
            .py(sizes::px(sizes::GAP_Y))
            .font(crate::typography::BODY.font())
            .text_size(crate::typography::BODY.size_px())
            .text_color(col(self.palette.text))
            .child(self.text.clone())
    }
}

/// Цвета значка кнопки-значка: обычный и (только у включённой) под курсором.
/// Под курсором значок в `anvil-ui` светлеет до `text`, а у нас значок —
/// canvas с запечённым цветом, поэтому hover-цвет рисуется вторым слоем,
/// проявляемым `group_hover` поopacity (см. рендер): без слушателей,
/// без состояния и без перерисовки от приложения — только стиль GPUI.
fn icon_colors(palette: &Palette, enabled: bool) -> (Rgba, Option<Rgba>) {
    let normal = resolve(Kind::Ghost, palette, State::Normal, enabled).fg;
    let hover = if enabled { Some(resolve(Kind::Ghost, palette, State::Hover, true).fg) } else { None };
    (normal, hover)
}

/// Группа hover-слоя значка: имя выводится из `id` кнопки, поэтому слои
/// разных кнопок не подсвечиваются чужим наведением, а одна и та же кнопка
/// между кадрами сохраняет группу (идентичность `id` стабильна по построению).
fn icon_group_name(id: &ElementId) -> SharedString {
    SharedString::from(format!("icon-button-{id}"))
}

/// Квадратная кнопка-значок 30×30: только с именем-подсказкой, значок 17
/// ([`sizes::ICON_BUTTON`]) по центру. Вид — как тихая текстовая кнопка
/// ([`Kind::Ghost`]): без фона до наведения, значок `weak`; отключённая —
/// плоская, значок `faint`, без фокуса и обработчиков. Активация — та же,
/// что у [`Button`]: клик GPUI (мышь и синтезированная клавиатура одним
/// путём) и Invoke, собственного обработчика клавиш нет.
#[derive(gpui::IntoElement)]
pub struct IconButton {
    identity: Identity,
    icon: Icon,
    palette: Palette,
    hint: Option<SharedString>,
    disabled: bool,
    focus: Option<FocusHandle>,
    handler: Option<CoreHandler>,
}

impl IconButton {
    /// Кнопка-значок с обязательными палитрой, `id` и именем; имя — оно же
    /// подсказка по умолчанию.
    pub fn new(palette: Palette, id: &'static str, icon: Icon, name: &'static str) -> IconButton {
        IconButton::from_identity(Identity::Static(Semantics::interactive(id, name)), icon, palette)
    }

    /// Списочная кнопка-значок: составной стабильный `id`
    /// ([`ElementId::named_usize`] или строковый ключ) и владеющее имя —
    /// как у [`Button::at`], без утечек.
    pub fn at(palette: Palette, id: ElementId, icon: Icon, name: impl Into<SharedString>) -> IconButton {
        IconButton::from_identity(Identity::Owned { id, name: name.into() }, icon, palette)
    }

    fn from_identity(identity: Identity, icon: Icon, palette: Palette) -> IconButton {
        IconButton { identity, icon, palette, hint: None, disabled: false, focus: None, handler: None }
    }

    fn element_id(&self) -> ElementId {
        identity_id(&self.identity)
    }

    fn accessible_name(&self) -> SharedString {
        identity_name(&self.identity)
    }

    /// Подсказка при наведении. Без вызова подсказкой служит имя для диктора;
    /// имя при этом не меняется — подсказка отдельна, имя обязательно.
    pub fn tooltip(mut self, hint: impl Into<SharedString>) -> IconButton {
        self.hint = Some(hint.into());
        self
    }

    /// Текст подсказки сейчас: переопределение или имя для диктора.
    fn hint_text(&self) -> SharedString {
        self.hint.clone().unwrap_or_else(|| self.accessible_name())
    }

    /// Отключённая: без фокуса, без Tab, без курсора-руки и без обработчиков;
    /// подсказка при наведении остаётся, узел с ролью и именем — тоже.
    pub fn disabled(mut self, disabled: bool) -> IconButton {
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида — как у [`Button::focus`].
    pub fn focus(mut self, focus: FocusHandle) -> IconButton {
        self.focus = Some(focus);
        self
    }

    /// Тот же обработчик, что у [`Button::on_click`]: одно ядро на клик,
    /// синтезированную клавиатуру GPUI и Invoke.
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> IconButton
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let core = cx.listener(move |view, _event, window, cx| {
            handler.borrow_mut()(view, window, cx);
        });
        self.handler = Some(Rc::new(core));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.disabled || self.focus.is_some(),
            "кнопка-значок {} без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))",
            self.element_id()
        );
        let palette = self.palette;
        let enabled = !self.disabled;
        let base = resolve(Kind::Ghost, &palette, State::Normal, enabled);

        let id = self.element_id();
        let name = self.accessible_name();
        debug_assert!(!name.is_empty(), "кнопка-значок без имени для диктора");
        let mut element = div().id(id.clone());
        element = match (&self.focus, enabled) {
            (Some(focus), true) => button_semantics(element, &name, focus),
            _ => element.role(Role::Button).aria_label(name),
        };

        // Значок: обычный слой всегда; hover-слой (цвет `text`) поверх — только
        // у включённой кнопки и только пока её группа под курсором. Никаких
        // слушателей и состояния: проявлений — стиль GPUI, как подложка hover.
        let (icon_fg, icon_hover_fg) = icon_colors(&palette, enabled);
        let mut icon_stack = div()
            .relative()
            .w(sizes::px(sizes::ICON_BUTTON))
            .h(sizes::px(sizes::ICON_BUTTON))
            .child(self.icon.element(sizes::px(sizes::ICON_BUTTON), col(icon_fg)));
        if let Some(hover_fg) = icon_hover_fg {
            icon_stack = icon_stack.child(
                div()
                    .absolute()
                    .inset_0()
                    .opacity(0.0)
                    .group_hover(icon_group_name(&id), |style| style.opacity(1.0))
                    .child(self.icon.element(sizes::px(sizes::ICON_BUTTON), col(hover_fg))),
            );
        }

        element = element
            .w(sizes::px(sizes::CONTROL_H))
            .h(sizes::px(sizes::CONTROL_H))
            .flex()
            .items_center()
            .justify_center()
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .border_1()
            .border_color(col(base.border.unwrap_or(TRANSPARENT)))
            .child(icon_stack);
        if let Some(fill) = base.fill {
            element = element.bg(col(fill));
        }

        if enabled {
            let hovered = resolve(Kind::Ghost, &palette, State::Hover, true);
            let pressed = resolve(Kind::Ghost, &palette, State::Pressed, true);
            // Группа hover-слоя значка — по этой кнопке, не общая по окну.
            element = element.group(icon_group_name(&self.element_id()));
            element = element
                .cursor_pointer()
                .hover(move |style| {
                    let style = match hovered.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(hovered.border.unwrap_or(TRANSPARENT)))
                })
                .active(move |style| {
                    let style = match pressed.fill {
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    };
                    style.border_color(col(pressed.border.unwrap_or(TRANSPARENT)))
                })
                .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
        }

        // Подсказка — всегда (имя для диктора — её же текст по умолчанию): у
        // отключённой подсказка объясняет действие не хуже включённой.
        let hint = self.hint_text();
        element =
            element.tooltip(move |_window, cx| AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette })));

        if fires(enabled, self.handler.is_some()) {
            // `fires` гарантирует обработчик; клавишного обработчика здесь нет:
            // Enter/Space синтезирует тот же клик сам GPUI, Invoke зовёт ядро.
            let handler = self.handler.clone().expect("fires без обработчика не срабатывает");
            let on_click = Rc::clone(&handler);
            element = element.on_click(move |event, window, cx| on_click(event, window, cx));
            element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                handler(&ClickEvent::default(), window, cx);
            });
        }

        element
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Фон, на котором кнопка может лежать в покое (для прозрачной тихой).
    fn resting(p: &Palette) -> [Rgba; 3] {
        [p.bg, p.card, p.surface]
    }

    #[test]
    fn normal_styles_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            let primary = resolve(Kind::Primary, &p, State::Normal, true);
            assert_eq!(primary.fill, Some(p.accent));
            assert_eq!(primary.fg, p.on_accent);
            assert_eq!(primary.border, None);
            assert!(primary.semibold, "главная кнопка — полужирная");

            let secondary = resolve(Kind::Secondary, &p, State::Normal, true);
            assert_eq!(secondary.fill, Some(p.raised));
            assert_eq!(secondary.border, Some(p.border));
            assert_eq!(secondary.fg, p.text);
            assert!(!secondary.semibold);

            let ghost = resolve(Kind::Ghost, &p, State::Normal, true);
            assert_eq!(ghost.fill, None);
            assert_eq!(ghost.border, None);
            assert_eq!(ghost.fg, p.weak);

            let danger = resolve(Kind::Danger, &p, State::Normal, true);
            assert_eq!(danger.fill, Some(p.badge_fill(p.danger)));
            assert_eq!(danger.border, Some(dim(p.danger, 0.5)));
            assert_eq!(danger.fg, p.danger);
        }
    }

    #[test]
    fn hover_and_pressed_follow_the_kit() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());

            let primary_hover = resolve(Kind::Primary, &p, State::Hover, true);
            let target = if dark { WHITE } else { BLACK };
            assert_eq!(primary_hover.fill, Some(lerp(p.accent, target, 0.08)));
            let primary_pressed = resolve(Kind::Primary, &p, State::Pressed, true);
            assert_eq!(primary_pressed.fill, Some(dim(p.accent, 0.85)));

            let secondary_hover = resolve(Kind::Secondary, &p, State::Hover, true);
            assert_eq!(secondary_hover.fill, Some(p.hover));
            assert_eq!(secondary_hover.border, Some(p.border_strong));
            let secondary_pressed = resolve(Kind::Secondary, &p, State::Pressed, true);
            assert_eq!(secondary_pressed.fill, Some(p.border));
            assert_eq!(secondary_pressed.border, Some(p.border_strong));

            let ghost_hover = resolve(Kind::Ghost, &p, State::Hover, true);
            assert_eq!(ghost_hover.fill, Some(p.hover));
            assert_eq!(ghost_hover.fg, p.text);

            // Danger: заливка и текст не меняются ни под курсором, ни под нажатием.
            for state in [State::Hover, State::Pressed] {
                let danger = resolve(Kind::Danger, &p, state, true);
                assert_eq!(danger.fill, Some(p.badge_fill(p.danger)));
                assert_eq!(danger.border, Some(p.danger));
                assert_eq!(danger.fg, p.danger);
            }
        }
    }

    #[test]
    fn disabled_is_flat_for_every_kind() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            for kind in [Kind::Primary, Kind::Secondary, Kind::Ghost, Kind::Danger] {
                for state in [State::Normal, State::Hover, State::Pressed] {
                    let style = resolve(kind, &p, state, false);
                    assert_eq!(style.fg, p.faint, "{kind:?}");
                    if kind == Kind::Ghost {
                        assert_eq!(style.fill, None, "{kind:?}");
                        assert_eq!(style.border, None, "{kind:?}");
                    } else {
                        assert_eq!(style.fill, Some(p.raised), "{kind:?}");
                        assert_eq!(style.border, Some(p.border), "{kind:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn enabled_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for kind in [Kind::Primary, Kind::Secondary, Kind::Danger] {
                    let style = resolve(kind, &p, State::Normal, true);
                    let fill = style.fill.expect("залитая кнопка");
                    let ratio = contrast(style.fg, fill);
                    assert!(ratio >= 4.5, "{kind:?} / {}: {ratio:.2}:1", accent.name);
                }
                let ghost = resolve(Kind::Ghost, &p, State::Normal, true);
                for under in resting(&p) {
                    let ratio = contrast(ghost.fg, under);
                    assert!(ratio >= 4.5, "тихая на покое / {}: {ratio:.2}:1", accent.name);
                }
            }
        }
    }

    // Клавиатурный путь (keydown+keyup -> синтезированный клик GPUI) покрыт живым стендом:
    // ручного обработчика клавиш у кнопки нет, поэтому двойного срабатывания быть не может.
    #[test]
    fn activation_needs_enabled_and_handler_on_every_channel() {
        assert!(fires(true, true));
        assert!(!fires(false, true), "отключённая не слушает ни мышь, ни клавиши, ни Invoke");
        assert!(!fires(true, false), "без обработчика каналы не вешаются");
        assert!(!fires(false, false));
    }

    #[test]
    fn constructor_defaults_label_to_name() {
        let p = Palette::new(false, Accent::default());
        let button = Button::primary(p, "save", "Сохранить");
        assert_eq!(&*button.accessible_name(), "Сохранить");
        assert_eq!(button.element_id(), ElementId::from("save"));
        assert_eq!(&*button.label, "Сохранить");
        let relabeled = Button::secondary(p, "open", "Открыть проект").label("Открыть");
        assert_eq!(&*relabeled.accessible_name(), "Открыть проект", "имя не выводится из подписи");
        assert_eq!(&*relabeled.label, "Открыть");
        assert!(!Button::ghost(p, "g", "Тихо").disabled);
        assert!(Button::ghost(p, "g", "Тихо").disabled(true).disabled);
    }

    #[test]
    fn list_rows_get_stable_distinct_ids() {
        let p = Palette::new(false, Accent::default());
        // Две строки одного списка: префикс общий, индекс разный — id разные,
        // а перестройка той же строки даёт тот же id (фокус и состояние не прыгают).
        let first = Button::secondary_at(p, ElementId::named_usize("project-open", 0), "Открыть Alpha");
        let second = Button::secondary_at(p, ElementId::named_usize("project-open", 1), "Открыть Beta");
        let rebuilt = Button::secondary_at(p, ElementId::named_usize("project-open", 0), "Открыть Alpha");
        assert_ne!(first.element_id(), second.element_id());
        assert_eq!(first.element_id(), rebuilt.element_id());
        assert_eq!(first.element_id(), ElementId::from(("project-open", 0usize)));

        // Ключ-строка вместо индекса — тоже стабильный и различный.
        let by_key = Button::ghost_at(p, ElementId::from(format!("project-{}", "beta")), "Открыть Beta");
        assert_ne!(by_key.element_id(), first.element_id());
        assert_eq!(&*by_key.accessible_name(), "Открыть Beta");
    }

    #[test]
    fn owned_name_needs_no_leak() {
        let p = Palette::new(false, Accent::default());
        // Имя собрано в format! и исходная строка уронена до любых проверок:
        // кнопка держит владеющую копию, утечка не нужна и недоступна из API.
        let button = {
            let dynamic = format!("Открыть {}", "проект-7");
            Button::danger_at(p, ElementId::named_usize("project-delete", 7), dynamic)
        };
        assert_eq!(&*button.accessible_name(), "Открыть проект-7");
        assert_eq!(&*button.label, "Открыть проект-7", "подпись по умолчанию — то же имя");
        let relabeled =
            Button::primary_at(p, ElementId::named_usize("row", 3), format!("Запуск {n}", n = 3)).label("Запуск");
        assert_eq!(&*relabeled.accessible_name(), "Запуск 3", "имя не выводится из подписи");
        assert_eq!(&*relabeled.label, "Запуск");
    }

    #[test]
    fn icon_button_name_is_the_hint_by_default() {
        let p = Palette::new(false, Accent::default());
        let button = IconButton::new(p, "refresh", Icon::Refresh, "Обновить");
        assert_eq!(&*button.accessible_name(), "Обновить");
        assert_eq!(&*button.hint_text(), "Обновить", "подсказка по умолчанию — имя для диктора");
        assert_eq!(button.element_id(), ElementId::from("refresh"));
        assert_eq!(button.icon, Icon::Refresh);
        let with_hint = IconButton::new(p, "gear", Icon::Gear, "Настройки").tooltip("Настройки · Ctrl+,");
        assert_eq!(&*with_hint.accessible_name(), "Настройки", "имя не меняется от подсказки");
        assert_eq!(&*with_hint.hint_text(), "Настройки · Ctrl+,");
    }

    #[test]
    fn icon_button_list_rows_and_disabled() {
        let p = Palette::new(true, Accent::default());
        let first = IconButton::at(p, ElementId::named_usize("row-tools", 0), Icon::Search, "Поиск");
        let second = IconButton::at(
            p,
            ElementId::named_usize("row-tools", 1),
            Icon::Search,
            format!("Поиск {name}", name = "по проекту"),
        );
        assert_ne!(first.element_id(), second.element_id());
        assert_eq!(
            first.element_id(),
            IconButton::at(p, ElementId::named_usize("row-tools", 0), Icon::Gear, "Ещё").element_id(),
            "id строки стабилен между кадрами"
        );
        assert_eq!(&*second.hint_text(), "Поиск по проекту", "владельческое имя без утечек — оно же подсказка");

        // Отключённая кнопка-значок: тихая подложка, значок faint, активации нет
        // (тот же предикат fires, что у текстовых кнопок).
        let disabled = IconButton::new(p, "search-off", Icon::Search, "Поиск").disabled(true);
        assert!(disabled.disabled);
        assert!(!fires(!disabled.disabled, true));
        for dark in [true, false] {
            let palette = Palette::new(dark, Accent::default());
            let style = resolve(Kind::Ghost, &palette, State::Normal, false);
            assert_eq!(style.fill, None);
            assert_eq!(style.fg, palette.faint);
            let normal = resolve(Kind::Ghost, &palette, State::Normal, true);
            assert_eq!(normal.fg, palette.weak, "включённый значок — weak, как в anvil-ui");
        }
        // Размер по STYLE: кнопка 30, значок 17.
        assert_eq!(sizes::CONTROL_H, 30.0);
        assert_eq!(sizes::ICON_BUTTON, 17.0);
    }

    #[test]
    fn icon_hover_layer_colors_and_group() {
        // Включённая: обычный значок weak, hover-слой — text (как icon_button
        // в anvil-ui: под курсором и нажатый значок светлеет до text).
        // Отключённая: единственный слой faint, hover-слоя нет вовсе.
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            assert_eq!(icon_colors(&p, true), (p.weak, Some(p.text)), "dark {dark}");
            assert_eq!(icon_colors(&p, false), (p.faint, None), "dark {dark}");
            assert_eq!(
                resolve(Kind::Ghost, &p, State::Pressed, true).fg,
                p.text,
                "dark {dark}: нажатый значок не темнее hover"
            );
        }
        // Группа hover-слоя — по id кнопки: чужая кнопка слой не проявит,
        // та же кнопка между кадрами группу сохраняет.
        let first = ElementId::named_usize("row-tools", 0);
        let second = ElementId::named_usize("row-tools", 1);
        assert_ne!(icon_group_name(&first), icon_group_name(&second));
        assert_eq!(icon_group_name(&first), icon_group_name(&first.clone()));
        assert_ne!(icon_group_name(&first), icon_group_name(&ElementId::from("row-tools")));
    }
}
