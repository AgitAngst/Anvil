//! Знаки предметов, чипы Пульта и цепочка состояний: [`ItemMark`],
//! [`MarkStack`], [`SourceChip`], [`RunningChip`], [`Chain`] — аналоги
//! `paint_mark`/`item_mark`/`mark_stack`, `source_chip`, `running_chip` и
//! [`ChainNode`]/`chain` в `anvil-ui` (`crates/anvil-ui/src/widgets.rs`), плюс
//! канвасные помощники [`fill_rect`] и [`paint_mark`] для своей отрисовки
//! вызывающего (аналог `fill_rect(ui, rect, цвет, скругление)` в egui-наборе).
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md` §9a:
//!
//! - знак предмета: скругление — четверть стороны, значок — 0.58 стороны
//!   посередине; нейтральный (`None`) — заливка `raised`, значок `text`, рамка
//!   1 px `border_strong`; акцентный — заливка `fill` акцента, значок
//!   `on_fill`, а у `AMBER` в светлой теме тёмная кромка 1 px (иначе 1.8:1 к
//!   фону) — см. [`mark_colors`] и `Palette::mark` в `anvil-ui`;
//! - стопка знаков: знаки 28, каждый следующий на 18 правее, кольцо 2 px цвета
//!   `under` и скругление кольца 9;
//! - чип источника: высота 20, радиус 4 ([`sizes::RADIUS_SMALL`]), без заливки,
//!   рамка 1 px `border_strong`, поля 7, слово 12 и моно-хвост 12.5 цвета
//!   `weak`, промежуток между ними 4;
//! - чип «Запущено»: пилюля 22 (радиус 11), заливка `raised` (под курсором
//!   `hover`), рамка 1 px `border`, знак 16 с отступом слева 3, имя 12 `text`,
//!   хвост моноширинный 12.5 `weak` через 6, справа 9;
//! - цепочка: высота 20, узлы через 22 (центры на 5, 27, 49…), звено между
//!   соседями 12×2 `border_strong`, текст 13 `text` через 10 после узлов.
//!   Состояния: `Running` — круг 5 `success`; `Stopped` — кольцо 4.25 `weak`;
//!   `Crashed` — круг 5 `danger` с крестом `card`; `Starting` — кольцо 4.25
//!   `border_strong` с дугой `accent_text` (старт −3π/4, размах π/2, 9 точек).
//!   Линия везде 1.5. Движения нет: `Starting` не крутится (как в egui-наборе),
//!   компонент статичен и кадров не просит — при «меньше движения» тот же вид.
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1 и как сделано
//! в [`crate::kbd`]/[`crate::text`]: именованный конструктор принимает `id` узла
//! и имя для диктора обязательными аргументами и сам ставит роль; создать
//! именованный компонент без имени нельзя. Вариант без узла — только явный
//! `::decorative(...)` (знак или чип внутри уже названного элемента). Цвет —
//! не единственный носитель смысла: у цепочки смысл несёт имя для диктора
//! ([`ChainNode::name`] на языке вызывающего), у знаков — значок и имя
//! владельца. Палитра — обязательный аргумент конструктора: запасной темы нет.
//!
//! [`RunningChip`] интерактивен, как кнопка набора: роль `Button`, имя, ручка
//! фокуса с остановкой Tab ([`.focus`](RunningChip::focus)) и обработчик
//! (`.on_click(cx, …)`) — клик мыши, Enter/Space на сфокусированном чипе
//! (синтезирует сам GPUI) и Invoke из дерева доступности зовут одно ядро ровно
//! один раз на нажатие; собственного обработчика клавиш нет. Видимая рамка
//! фокуса — общая [`focus_ring`](crate::a11y::focus_ring) (2 px `accent_text`).
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod chips;
//! pub use chips::{Chain, ChainNode, ItemMark, MarkStack, RunningChip, SourceChip};
//!
//! // отрисовка (palette и lang — из состояния вида программы):
//! ItemMark::decorative(palette, Some(Accent::VIOLET), Icon::Hive, 28.0)
//! SourceChip::new(palette, "src-chip", tr(lang, "установлена `0.4.0`"), tr(lang, "установлена"))
//!     .mono("0.4.0")
//! RunningChip::new(palette, "run-chip", running_chip_name("Lantern", "2:14"), Some(Accent::VIOLET), Icon::Hive, "Lantern")
//!     .tail("2:14").focus(focus_run.clone()).on_click(cx, |this, _, cx| this.open_run(cx))
//! Chain::new(palette, "svc-chain", tr(lang, "2 из 4 работают"), &[ChainNode::Running, ChainNode::Starting])
//!     .text(tr(lang, "2 из 4 работают"))
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, Background, BorderStyle, Bounds, ClickEvent, Context, Corners, Edges, ElementId, FocusHandle, Hsla, PaintQuad,
    PathBuilder, Pixels, Rgba, Role, SharedString, Window, canvas, div, point, px,
};

use crate::a11y::{button_semantics, focus_ring};
use crate::icons::{self, Icon};
use crate::lang::Lang;
use crate::palette::{Accent, Palette};
use crate::sizes;

/// Личность компонента: именованный узел дерева доступности или явная
/// декоративность (как в [`crate::text`]).
enum Identity {
    Named { id: ElementId, name: SharedString },
    Decorative,
}

impl Identity {
    fn named(id: ElementId, name: impl Into<SharedString>) -> Identity {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "чип без имени для диктора");
        Identity::Named { id, name }
    }

    #[allow(dead_code)] // читают тесты; рендер идёт через Identity напрямую
    fn element_id(&self) -> Option<ElementId> {
        match self {
            Identity::Named { id, .. } => Some(id.clone()),
            Identity::Decorative => None,
        }
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        match self {
            Identity::Named { name, .. } => Some(name.clone()),
            Identity::Decorative => None,
        }
    }
}

/// Цвет GPUI из канала палитры (как `col` в `kbd` и `buttons`).
fn col(color: Rgba) -> Hsla {
    color.into()
}

/// Единое ядро активации [`RunningChip`]: то же, что у кнопки набора
/// (см. шапку модуля). Обработчик ставит вызывающий через `cx.listener`.
type CoreHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

// ─── Заливка и знак предмета ─────────────────────────────────────────────────

/// Цвета знака предмета: заливка, значок и внутренняя кромка, если она нужна —
/// то же, что `Palette::mark` в `anvil-ui` (`theme.rs`):
/// `None` — нейтральный знак (`raised` / `text` / рамка `border_strong`),
/// акцентный — `fill` / `on_fill` акцента, а у `AMBER` в светлой теме тёмная
/// кромка `black 89/255` (янтарь на светлом фоне иначе не виден).
pub fn mark_colors(palette: &Palette, accent: Option<Accent>) -> (Rgba, Rgba, Option<Rgba>) {
    match accent {
        None => (palette.raised, palette.text, Some(palette.border_strong)),
        Some(a) => {
            let s = a.swatch(palette.dark);
            let edge = (!palette.dark && a == Accent::AMBER).then(|| Rgba { r: 0.0, g: 0.0, b: 0.0, a: 89.0 / 255.0 });
            (s.fill, s.on_fill, edge)
        }
    }
}

/// Скругление знака предмета: четверть стороны, округлённая до пикселя —
/// как `(rect.width() * 0.25).round() as u8` в egui-наборе.
fn mark_corner(size: f32) -> f32 {
    (size * 0.25).round()
}

/// Сторона значка внутри знака предмета: 0.58 стороны знака.
fn mark_inner(size: f32) -> f32 {
    size * 0.58
}

/// Скруглённый прямоугольник-подложка для своей канвасной отрисовки —
/// аналог `fill_rect(ui, rect, цвет, скругление)` в egui-наборе: в GPUI
/// прямоугольник рисует `Window::paint_quad` внутри `canvas`-paint.
pub fn fill_rect(window: &mut Window, bounds: Bounds<Pixels>, color: Rgba, corner: f32) {
    let corner = corner.max(0.0);
    window.paint_quad(PaintQuad {
        bounds,
        corner_radii: Corners::all(px(corner)),
        background: Background::from(col(color)),
        border_widths: Edges::all(px(0.0)),
        border_color: col(color),
        border_style: BorderStyle::default(),
    });
}

/// Нарисовать знак предмета в `bounds`: квадрат со скруглением в четверть
/// стороны и значок посередине — аналог `paint_mark` в egui-наборе, для
/// канвасной отрисовки вызывающего. Кромка 1 px рисуется внутри квадрата
/// (`StrokeKind::Inside` в egui), как рамка `paint_quad`.
pub fn paint_mark(window: &mut Window, bounds: Bounds<Pixels>, palette: &Palette, accent: Option<Accent>, icon: Icon) {
    let (fill, fg, edge) = mark_colors(palette, accent);
    let side = bounds.size.width.as_f32().min(bounds.size.height.as_f32());
    let corner = mark_corner(side);
    window.paint_quad(PaintQuad {
        bounds,
        corner_radii: Corners::all(px(corner)),
        background: Background::from(col(fill)),
        border_widths: Edges::all(px(if edge.is_some() { 1.0 } else { 0.0 })),
        border_color: edge.map_or(col(fill), col),
        border_style: BorderStyle::default(),
    });
    let inner = mark_inner(side);
    let center = bounds.center();
    let inner_bounds =
        Bounds::new(point(center.x - px(inner / 2.0), center.y - px(inner / 2.0)), gpui::size(px(inner), px(inner)));
    icons::paint(window, inner_bounds, icon, fg);
}

/// Знак предмета заданного размера: 16 — чипы и история, 28 — строки, 40 —
/// заголовок службы, 56 — страница предмета (как `item_mark` в egui-наборе).
/// Именованный вариант — узел `Label` с именем для диктора; декоративный —
/// знак внутри уже названного элемента (чипа, строки).
#[derive(IntoElement)]
pub struct ItemMark {
    identity: Identity,
    palette: Palette,
    accent: Option<Accent>,
    icon: Icon,
    size: f32,
}

impl ItemMark {
    /// Знак предмета: палитра, `id`, имя для диктора, акцент, значок и размер
    /// обязательны. Размер неположительный или неконечный паникует сразу.
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        accent: Option<Accent>,
        icon: Icon,
        size: f32,
    ) -> ItemMark {
        ItemMark::at(palette, ElementId::from(id), name, accent, icon, size)
    }

    /// Знак предмета в списке: составной `id` и владеющее имя.
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        accent: Option<Accent>,
        icon: Icon,
        size: f32,
    ) -> ItemMark {
        assert!(size > 0.0 && size.is_finite(), "знак предмета с размером {size}");
        let identity = Identity::named(id, name);
        ItemMark { identity, palette, accent, icon, size }
    }

    /// Декоративный знак без узла доступности (внутри уже названного чипа или
    /// строки — его имя уже несёт смысл).
    pub fn decorative(palette: Palette, accent: Option<Accent>, icon: Icon, size: f32) -> ItemMark {
        assert!(size > 0.0 && size.is_finite(), "знак предмета с размером {size}");
        ItemMark { identity: Identity::Decorative, palette, accent, icon, size }
    }

    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }
}

impl RenderOnce for ItemMark {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let (fill, fg, edge) = mark_colors(&palette, self.accent);
        let inner = mark_inner(self.size);
        let mut element = div()
            .w(sizes::px(self.size))
            .h(sizes::px(self.size))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(sizes::px(mark_corner(self.size)))
            .bg(col(fill))
            .child(self.icon.element(sizes::px(inner), col(fg)));
        if let Some(edge) = edge {
            element = element.border_1().border_color(col(edge));
        }
        match &self.identity {
            Identity::Named { id, name } => {
                element.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => element.into_any_element(),
        }
    }
}

/// Сторона знака в стопке, px (как `size = 28.0` в egui-наборе).
const STACK_SIZE: f32 = 28.0;
/// Шаг стопки: каждый следующий знак на 18 правее предыдущего.
const STACK_STEP: f32 = 18.0;
/// Кольцо стопки выступает на 2 px за знак со всех сторон.
const STACK_RING: f32 = 2.0;

/// Ширина стопки из `count` знаков: 0 при пустом списке, иначе
/// `28 + 18 * (count - 1)` — как в egui-наборе.
fn mark_stack_width(count: usize) -> f32 {
    if count == 0 { 0.0 } else { STACK_SIZE + STACK_STEP * (count - 1) as f32 }
}

/// Стопка знаков предметов: знаки 28, каждый следующий на 18 правее, с кольцом
/// 2 px цвета `under` (задел под наборы Пульта) — аналог `mark_stack` в
/// egui-наборе. Пустой список занимает 0×28 и ничего не рисует. `under` —
/// токен палитры фона под стопкой (обычно `card` или `bg`).
#[derive(IntoElement)]
pub struct MarkStack {
    identity: Identity,
    palette: Palette,
    marks: Vec<(Option<Accent>, Icon)>,
    under: Rgba,
}

impl MarkStack {
    /// Стопка: палитра, `id`, имя для диктора, знаки и цвет `under` обязательны.
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        marks: &[(Option<Accent>, Icon)],
        under: Rgba,
    ) -> MarkStack {
        MarkStack::at(palette, ElementId::from(id), name, marks, under)
    }

    /// Стопка в списке: составной `id` и владеющее имя.
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        marks: &[(Option<Accent>, Icon)],
        under: Rgba,
    ) -> MarkStack {
        let identity = Identity::named(id, name);
        MarkStack { identity, palette, marks: marks.to_vec(), under }
    }

    /// Декоративная стопка без узла доступности (внутри уже названной строки).
    pub fn decorative(palette: Palette, marks: &[(Option<Accent>, Icon)], under: Rgba) -> MarkStack {
        MarkStack { identity: Identity::Decorative, palette, marks: marks.to_vec(), under }
    }

    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }
}

impl RenderOnce for MarkStack {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let width = mark_stack_width(self.marks.len());
        let mut stack = div().relative().w(sizes::px(width)).h(sizes::px(STACK_SIZE)).flex_none();
        for (i, (accent, icon)) in self.marks.iter().enumerate() {
            let left = STACK_STEP * i as f32;
            stack = stack
                .child(
                    div()
                        .absolute()
                        .left(sizes::px(left - STACK_RING))
                        .top(sizes::px(-STACK_RING))
                        .w(sizes::px(STACK_SIZE + 2.0 * STACK_RING))
                        .h(sizes::px(STACK_SIZE + 2.0 * STACK_RING))
                        .rounded(sizes::px(9.0))
                        .bg(col(self.under)),
                )
                .child(
                    div()
                        .absolute()
                        .left(sizes::px(left))
                        .top(sizes::px(0.0))
                        .child(ItemMark::decorative(palette, *accent, *icon, STACK_SIZE)),
                );
        }
        match &self.identity {
            Identity::Named { id, name } => {
                stack.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => stack.into_any_element(),
        }
    }
}

// ─── Чипы источника и запущенного ────────────────────────────────────────────

/// Высота чипа источника, px (как `Vec2::new(..., 20.0)` в egui-наборе).
const SOURCE_CHIP_H: f32 = 20.0;
/// Боковое поле чипа источника: ширина в egui-наборе — содержимое + 14.
const SOURCE_CHIP_PAD_X: f32 = 7.0;
/// Промежуток между словом и моно-хвостом чипа источника.
const SOURCE_CHIP_GAP: f32 = 4.0;

/// Чип источника: что запустится — «установлена `0.4.0`», «сборка `2353af9`»,
/// «не установлена». Без заливки, в рамке 1 px `border_strong` — одинаково
/// читается на любом фоне строки. Не интерактивен: фокуса и остановки Tab нет.
#[derive(IntoElement)]
pub struct SourceChip {
    identity: Identity,
    palette: Palette,
    word: SharedString,
    mono: Option<SharedString>,
}

impl SourceChip {
    /// Чип источника: палитра, `id`, имя для диктора и слово обязательны.
    /// Подпись по умолчанию совпадает с именем; другую ставят `.word(...)`,
    /// моно-хвост — `.mono(...)` (как `Option<&str>` в egui-варианте).
    pub fn new(palette: Palette, id: &'static str, name: &'static str, word: &'static str) -> SourceChip {
        SourceChip::at(palette, ElementId::from(id), name, word)
    }

    /// Чип источника в списке: составной `id` и владеющее имя.
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        word: impl Into<SharedString>,
    ) -> SourceChip {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        let word: SharedString = word.into();
        assert!(!word.is_empty(), "чип источника без слова");
        SourceChip { identity, palette, word, mono: None }
    }

    /// Декоративный чип без узла доступности (внутри уже названной строки,
    /// чьё имя уже включает источник).
    pub fn decorative(palette: Palette, word: impl Into<SharedString>) -> SourceChip {
        let word: SharedString = word.into();
        assert!(!word.is_empty(), "чип источника без слова");
        SourceChip { identity: Identity::Decorative, palette, word, mono: None }
    }

    /// Слово на экране. Имя для диктора остаётся аргументом конструктора
    /// и из слова не выводится.
    pub fn word(mut self, word: impl Into<SharedString>) -> SourceChip {
        self.word = word.into();
        self
    }

    /// Моноширинный хвост после слова (`0.4.0`, `2353af9`); пустой — без хвоста,
    /// как пустой `tail` у чипа «Запущено» в egui-наборе.
    pub fn mono(mut self, mono: impl Into<SharedString>) -> SourceChip {
        let mono: SharedString = mono.into();
        self.mono = (!mono.is_empty()).then_some(mono);
        self
    }

    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }
}

impl RenderOnce for SourceChip {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.word.is_empty(), "чип источника без слова");
        let palette = self.palette;
        let mut chip = div()
            .h(sizes::px(SOURCE_CHIP_H))
            .px(sizes::px(SOURCE_CHIP_PAD_X))
            .flex()
            .flex_none()
            .items_center()
            .whitespace_nowrap()
            .rounded(sizes::px(sizes::RADIUS_SMALL))
            .border_1()
            .border_color(col(palette.border_strong))
            .font(crate::typography::SMALL.font())
            .text_size(crate::typography::SMALL.size_px())
            .text_color(col(palette.weak))
            .child(div().flex_none().child(self.word.clone()));
        if let Some(mono) = &self.mono {
            chip = chip.child(div().w(sizes::px(SOURCE_CHIP_GAP)).flex_none()).child(
                div()
                    .flex_none()
                    .font(crate::typography::MONO.font())
                    .text_size(crate::typography::MONO.size_px())
                    .child(mono.clone()),
            );
        }
        match &self.identity {
            Identity::Named { id, name } => {
                chip.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => chip.into_any_element(),
        }
    }
}

/// Высота чипа «Запущено», px (пилюля 22 в egui-наборе).
const RUNNING_CHIP_H: f32 = 22.0;
/// Отступ слева до знака в чипе «Запущено» (знак начинается через 3 px).
const RUNNING_CHIP_PAD_L: f32 = 3.0;
/// Отступ справа в чипе «Запущено» (9 px после имени или хвоста).
const RUNNING_CHIP_PAD_R: f32 = 9.0;
/// Промежуток знак–имя и имя–хвост в чипе «Запущено».
const RUNNING_CHIP_GAP: f32 = 6.0;

/// Имя чипа «Запущено» для диктора по имени и хвосту — то же, что
/// `format!("{label} {tail}")` в egui-наборе, только без хвостового пробела
/// у пустого хвоста: «Lantern 2:14», а без времени — просто «Lantern».
pub fn running_chip_name(label: &str, tail: &str) -> String {
    if tail.is_empty() { label.to_owned() } else { format!("{label} {tail}") }
}

/// Чип «Запущено» в строке состояния: знак 16, имя, хвост моно (`2:14`,
/// `:18731`). Нажимается: открывает страницу предмета. Активация — как у
/// кнопки набора (см. шапку модуля): нужен обработчик и ручка фокуса.
#[derive(IntoElement)]
pub struct RunningChip {
    identity: Identity,
    palette: Palette,
    accent: Option<Accent>,
    icon: Icon,
    label: SharedString,
    tail: SharedString,
    focus: Option<FocusHandle>,
    handler: Option<CoreHandler>,
}

impl RunningChip {
    /// Чип запущенного: палитра, `id`, имя для диктора, акцент, значок и
    /// имя предмета обязательны. Имя для диктора собирает вызывающий —
    /// например [`running_chip_name`] из имени и хвоста на своём языке.
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        accent: Option<Accent>,
        icon: Icon,
        label: &'static str,
    ) -> RunningChip {
        RunningChip::at(palette, ElementId::from(id), name, accent, icon, label)
    }

    /// Чип запущенного в списке: составной `id` и владеющее имя.
    pub fn at(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        accent: Option<Accent>,
        icon: Icon,
        label: impl Into<SharedString>,
    ) -> RunningChip {
        let identity = Identity::named(id, name);
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "чип запущенного без имени предмета");
        RunningChip {
            identity,
            palette,
            accent,
            icon,
            label,
            tail: SharedString::default(),
            focus: None,
            handler: None,
        }
    }

    /// Моноширинный хвост после имени (`2:14`, `:18731`); пустой — без хвоста.
    pub fn tail(mut self, tail: impl Into<SharedString>) -> RunningChip {
        self.tail = tail.into();
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]) — как у кнопки набора.
    pub fn focus(mut self, focus: FocusHandle) -> RunningChip {
        self.focus = Some(focus);
        self
    }

    /// Обработчик активации: его зовут клик мыши, Enter/Space на
    /// сфокусированном чипе и Invoke из дерева доступности — ровно один раз
    /// на нажатие (см. шапку модуля).
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> RunningChip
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

    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }
}

impl RenderOnce for RunningChip {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.focus.is_some(),
            "чип запущенного без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))"
        );
        assert!(!self.label.is_empty(), "чип запущенного без имени предмета");
        let palette = self.palette;
        let id = self.identity.element_id().expect("у чипа запущенного всегда есть id");
        let name = self.identity.accessible_name().expect("у чипа запущенного всегда есть имя");
        debug_assert!(!name.is_empty(), "чип запущенного без имени для диктора");

        let mut element = div().id(id);
        element = match &self.focus {
            Some(focus) => button_semantics(element, &name, focus),
            None => element.role(Role::Button).aria_label(name.clone()),
        };
        element = element
            .h(sizes::px(RUNNING_CHIP_H))
            .pl(sizes::px(RUNNING_CHIP_PAD_L))
            .pr(sizes::px(RUNNING_CHIP_PAD_R))
            .flex()
            .flex_none()
            .items_center()
            .gap(sizes::px(RUNNING_CHIP_GAP))
            .whitespace_nowrap()
            .rounded(sizes::px(RUNNING_CHIP_H / 2.0))
            .border_1()
            .border_color(col(palette.border))
            .bg(col(palette.raised))
            .cursor_pointer()
            .hover(move |style| style.bg(col(palette.hover)))
            .child(ItemMark::decorative(palette, self.accent, self.icon, sizes::ICON_IN_CONTROL))
            .child(
                div()
                    .flex_none()
                    .font(crate::typography::SMALL.font())
                    .text_size(crate::typography::SMALL.size_px())
                    .text_color(col(palette.text))
                    .child(self.label.clone()),
            );
        if !self.tail.is_empty() {
            element = element.child(
                div()
                    .flex_none()
                    .font(crate::typography::MONO.font())
                    .text_size(crate::typography::MONO.size_px())
                    .text_color(col(palette.weak))
                    .child(self.tail.clone()),
            );
        }
        if self.focus.is_some() {
            element = focus_ring(element, &palette);
        }
        if let Some(handler) = &self.handler {
            let on_click = Rc::clone(handler);
            let a11y_handler = Rc::clone(handler);
            element = element.on_click(move |event, window, cx| on_click(event, window, cx)).on_a11y_action(
                gpui::AccessibleAction::Click,
                move |_data, window, cx| {
                    a11y_handler(&ClickEvent::default(), window, cx);
                },
            );
        }
        element.into_any_element()
    }
}

// ─── Цепочка состояний ───────────────────────────────────────────────────────

/// Узел цепочки — см. [`Chain`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChainNode {
    /// Работает: круг `success`.
    Running,
    /// Остановлен: кольцо `weak`.
    Stopped,
    /// Упал: круг `danger` с крестом `card`.
    Crashed,
    /// Запускается: кольцо `border_strong` с дугой `accent_text`.
    Starting,
}

impl ChainNode {
    /// Имя узла для диктора на языке `lang` — смысл нельзя передавать только
    /// цветом (как «состояние прочитано» у точки): вызывающий собирает из
    /// этих слов имя цепочки целиком, а текст на экране — свой.
    pub fn name(self, lang: Lang) -> &'static str {
        match (self, lang) {
            (ChainNode::Running, Lang::Ru) => "работает",
            (ChainNode::Running, Lang::En) => "running",
            (ChainNode::Stopped, Lang::Ru) => "остановлен",
            (ChainNode::Stopped, Lang::En) => "stopped",
            (ChainNode::Crashed, Lang::Ru) => "упал",
            (ChainNode::Crashed, Lang::En) => "crashed",
            (ChainNode::Starting, Lang::Ru) => "запускается",
            (ChainNode::Starting, Lang::En) => "starting",
        }
    }
}

/// Коробка узла цепочки, px: круг радиуса 5 вписывается в 10×10.
const NODE_BOX: f32 = 10.0;
/// Радиус залитого узла (`Running`, `Crashed`).
const NODE_RADIUS: f32 = 5.0;
/// Радиус кольца и дуги (`Stopped`, `Starting`): `circle_stroke(..., 4.25, …)`.
const NODE_RING_RADIUS: f32 = 4.25;
/// Толщина линий цепочки (звено креста, кольцо, дуга). Звено между узлами
/// рисуется в egui прямоугольником 12×2 без обводки — здесь тем же.
const NODE_STROKE: f32 = 1.5;
/// Расстояние между центрами соседних узлов цепочки.
const NODE_STEP: f32 = 22.0;
/// Высота цепочки.
const CHAIN_H: f32 = 20.0;
/// Промежуток между узлами и текстом цепочки.
const CHAIN_TEXT_GAP: f32 = 10.0;

/// Центры узлов цепочки от левого края: 5, 27, 49… (как `5.0 + 22.0 * i`).
#[allow(dead_code)] // геометрию держит тест; рендер идёт через flex-ряд с теми же числами
fn node_centers(count: usize) -> Vec<f32> {
    (0..count).map(|i| NODE_BOX / 2.0 + NODE_STEP * i as f32).collect()
}

/// Ширина одних узлов без текста: 0 при пустом списке, иначе
/// `10 + 22 * (count - 1)` — как `nodes_w` в egui-наборе.
#[allow(dead_code)] // геометрию держит тест; рендер идёт через flex-ряд с теми же числами
fn nodes_width(count: usize) -> f32 {
    if count == 0 { 0.0 } else { NODE_BOX + NODE_STEP * (count - 1) as f32 }
}

/// Точки дуги `Starting` вокруг центра `(cx, cy)`: старт −3π/4, размах π/2,
/// 9 точек по радиусу кольца — та же математика, что в egui-наборе.
fn starting_arc_points(cx: f32, cy: f32) -> Vec<(f32, f32)> {
    use std::f32::consts::FRAC_PI_2;
    use std::f32::consts::FRAC_PI_4;
    let start = -FRAC_PI_2 - FRAC_PI_4;
    (0..=8)
        .map(|k| {
            let a = start + FRAC_PI_2 * k as f32 / 8.0;
            (cx + a.cos() * NODE_RING_RADIUS, cy + a.sin() * NODE_RING_RADIUS)
        })
        .collect()
}

/// Элемент одного узла цепочки в коробке 10×10 (см. шапку модуля).
fn node_element(node: ChainNode, palette: &Palette) -> gpui::AnyElement {
    match node {
        ChainNode::Running => div()
            .w(sizes::px(NODE_BOX))
            .h(sizes::px(NODE_BOX))
            .flex_none()
            .rounded(sizes::px(NODE_RADIUS))
            .bg(col(palette.success))
            .into_any_element(),
        ChainNode::Stopped | ChainNode::Starting => {
            let ring_color = if matches!(node, ChainNode::Stopped) { palette.weak } else { palette.border_strong };
            let arc_color = palette.accent_text;
            let starting = matches!(node, ChainNode::Starting);
            canvas(
                move |_bounds, _window, _cx| (),
                move |bounds, _state, window, _cx| {
                    let center = bounds.center();
                    let (cx, cy) = (center.x.as_f32(), center.y.as_f32());
                    let mut ring = PathBuilder::stroke(px(NODE_STROKE));
                    ring.move_to(point(px(cx + NODE_RING_RADIUS), px(cy)));
                    ring.arc_to(
                        point(px(NODE_RING_RADIUS), px(NODE_RING_RADIUS)),
                        px(0.0),
                        false,
                        true,
                        point(px(cx - NODE_RING_RADIUS), px(cy)),
                    );
                    ring.arc_to(
                        point(px(NODE_RING_RADIUS), px(NODE_RING_RADIUS)),
                        px(0.0),
                        false,
                        true,
                        point(px(cx + NODE_RING_RADIUS), px(cy)),
                    );
                    if let Ok(path) = ring.build() {
                        window.paint_path(path, col(ring_color));
                    }
                    if starting {
                        let mut arc = PathBuilder::stroke(px(NODE_STROKE));
                        if let Some((first, rest)) = starting_arc_points(cx, cy).split_first() {
                            arc.move_to(point(px(first.0), px(first.1)));
                            for p in rest {
                                arc.line_to(point(px(p.0), px(p.1)));
                            }
                        }
                        if let Ok(path) = arc.build() {
                            window.paint_path(path, col(arc_color));
                        }
                    }
                },
            )
            .size(sizes::px(NODE_BOX))
            .into_any_element()
        }
        ChainNode::Crashed => {
            let cross = palette.card;
            div()
                .relative()
                .w(sizes::px(NODE_BOX))
                .h(sizes::px(NODE_BOX))
                .flex_none()
                .rounded(sizes::px(NODE_RADIUS))
                .bg(col(palette.danger))
                .child(
                    canvas(
                        move |_bounds, _window, _cx| (),
                        move |bounds, _state, window, _cx| {
                            let center = bounds.center();
                            let (cx, cy) = (center.x.as_f32(), center.y.as_f32());
                            let mut cross_path = PathBuilder::stroke(px(NODE_STROKE));
                            cross_path.move_to(point(px(cx - 2.0), px(cy - 2.0)));
                            cross_path.line_to(point(px(cx + 2.0), px(cy + 2.0)));
                            cross_path.move_to(point(px(cx + 2.0), px(cy - 2.0)));
                            cross_path.line_to(point(px(cx - 2.0), px(cy + 2.0)));
                            if let Ok(path) = cross_path.build() {
                                window.paint_path(path, col(cross));
                            }
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .into_any_element()
        }
    }
}

/// Цепочка состояний (задел под наборы Пульта): узлы по порядку шагов и справа
/// текст («2 из 3 работают») — аналог `chain` в egui-наборе. Не интерактивна:
/// фокуса и остановки Tab нет, смысл узлам даёт имя для диктора целиком
/// (вызывающий собирает его, например, из [`ChainNode::name`]).
#[derive(IntoElement)]
pub struct Chain {
    identity: Identity,
    palette: Palette,
    nodes: Vec<ChainNode>,
    text: SharedString,
}

impl Chain {
    /// Цепочка: палитра, `id`, имя для диктора и узлы обязательны; текст
    /// справа ставят `.text(...)` (по умолчанию пустой — только узлы).
    pub fn new(palette: Palette, id: &'static str, name: &'static str, nodes: &[ChainNode]) -> Chain {
        Chain::at(palette, ElementId::from(id), name, nodes)
    }

    /// Цепочка в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, nodes: &[ChainNode]) -> Chain {
        let identity = Identity::named(id, name);
        Chain { identity, palette, nodes: nodes.to_vec(), text: SharedString::default() }
    }

    /// Декоративная цепочка без узла доступности (внутри уже названной
    /// строки, чьё имя уже включает состояния).
    pub fn decorative(palette: Palette, nodes: &[ChainNode]) -> Chain {
        Chain { identity: Identity::Decorative, palette, nodes: nodes.to_vec(), text: SharedString::default() }
    }

    /// Текст справа от узлов; имя для диктора остаётся аргументом
    /// конструктора и из текста не выводится.
    pub fn text(mut self, text: impl Into<SharedString>) -> Chain {
        self.text = text.into();
        self
    }

    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }
}

impl RenderOnce for Chain {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let mut row = div().h(sizes::px(CHAIN_H)).flex().flex_none().items_center().whitespace_nowrap();
        for (i, node) in self.nodes.iter().enumerate() {
            if i > 0 {
                row = row.child(
                    div()
                        .w(sizes::px(NODE_STEP - NODE_BOX))
                        .h(sizes::px(2.0))
                        .flex_none()
                        .bg(col(palette.border_strong)),
                );
            }
            row = row.child(node_element(*node, &palette));
        }
        if !self.text.is_empty() {
            row = row.child(
                div()
                    .flex_none()
                    .ml(sizes::px(CHAIN_TEXT_GAP))
                    .font(crate::typography::NOTE.font())
                    .text_size(crate::typography::NOTE.size_px())
                    .text_color(col(palette.text))
                    .child(self.text.clone()),
            );
        }
        match &self.identity {
            Identity::Named { id, name } => {
                row.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => row.into_any_element(),
        }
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

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Цвета знака — `Palette::mark` в `anvil-ui`: нейтральный на обеих темах,
    /// акцентный без кромки, янтарь в светлой теме с тёмной кромкой 89/255.
    #[test]
    fn mark_colors_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            assert_eq!(mark_colors(&p, None), (p.raised, p.text, Some(p.border_strong)), "dark {dark}");
            let violet = Accent::VIOLET.swatch(dark);
            assert_eq!(mark_colors(&p, Some(Accent::VIOLET)), (violet.fill, violet.on_fill, None), "dark {dark}");
            let amber = Accent::AMBER.swatch(dark);
            let edge = mark_colors(&p, Some(Accent::AMBER));
            assert_eq!(edge.0, amber.fill, "dark {dark}");
            assert_eq!(edge.1, amber.on_fill, "dark {dark}");
            if dark {
                assert_eq!(edge.2, None, "в тёмной теме кромки у янтаря нет");
            } else {
                let e = edge.2.expect("в светлой теме у янтаря кромка");
                assert_eq!((e.r, e.g, e.b), (0.0, 0.0, 0.0), "кромка — чёрный");
                assert!((e.a - 89.0 / 255.0).abs() < 1e-6, "альфа кромки 89/255, не {e:?}");
            }
        }
    }

    /// Значок знака и текст чипов читаются на своих фонах в обеих темах и у
    /// всех акцентов: нейтральный знак `text` на `raised`; слово и моно чипа
    /// источника `weak` на фонах строки; имя и хвост чипа запущенного —
    /// `text`/`weak` на `raised` и `hover`.
    #[test]
    fn chip_texts_read_on_their_backgrounds() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                assert!(contrast(p.text, p.raised) >= 4.5, "нейтральный знак / {} / dark {dark}", accent.name);
                for under in [p.bg, p.card, p.surface] {
                    assert!(contrast(p.weak, under) >= 4.5, "чип источника / {} / dark {dark}", accent.name);
                }
                for under in [p.raised, p.hover] {
                    assert!(contrast(p.text, under) >= 4.5, "имя запущенного / {} / dark {dark}", accent.name);
                    assert!(contrast(p.weak, under) >= 4.5, "хвост запущенного / {} / dark {dark}", accent.name);
                }
                // Значок акцентного знака: on_fill на своей заливке.
                let (fill, fg, _) = mark_colors(&p, Some(accent));
                assert_eq!(fill.a, 1.0, "заливка знака непрозрачна / {} / dark {dark}", accent.name);
                assert!(contrast(fg, fill) >= 4.5, "знак акцента / {} / dark {dark}", accent.name);
            }
        }
    }

    /// Геометрия знака: скругление — четверть стороны (16→4, 28→7, 40→10,
    /// 56→14), значок — 0.58 стороны (`sizes` из `STYLE.md` §9a).
    #[test]
    fn mark_geometry_matches_the_kit() {
        assert_eq!(mark_corner(16.0), 4.0);
        assert_eq!(mark_corner(28.0), 7.0);
        assert_eq!(mark_corner(40.0), 10.0);
        assert_eq!(mark_corner(56.0), 14.0);
        assert!((mark_inner(28.0) - 16.24).abs() < 1e-4, "значок в знаке 28: {}", mark_inner(28.0));
        assert!((mark_inner(16.0) - 9.28).abs() < 1e-4);
        assert_eq!(SOURCE_CHIP_H, 20.0);
        assert_eq!(RUNNING_CHIP_H, 22.0);
        assert_eq!(sizes::ICON_IN_CONTROL, 16.0);
    }

    /// Стопка: ширина 0/28/46/64 при 0/1/2/3 знаках, шаг 18, кольцо 2.
    #[test]
    fn mark_stack_width_matches_anvil_ui() {
        assert_eq!(mark_stack_width(0), 0.0);
        assert_eq!(mark_stack_width(1), 28.0);
        assert_eq!(mark_stack_width(2), 46.0);
        assert_eq!(mark_stack_width(3), 64.0);
        assert_eq!(STACK_STEP, 18.0);
        assert_eq!(STACK_RING, 2.0);
    }

    /// Цепочка: центры 5/27/49, ширина узлов 0/10/54 при 0/1/3, высота 20.
    #[test]
    fn chain_geometry_matches_anvil_ui() {
        assert_eq!(node_centers(0), Vec::<f32>::new());
        assert_eq!(node_centers(3), vec![5.0, 27.0, 49.0]);
        assert_eq!(nodes_width(0), 0.0);
        assert_eq!(nodes_width(1), 10.0);
        assert_eq!(nodes_width(3), 54.0);
        assert_eq!(CHAIN_H, 20.0);
        assert_eq!(NODE_STEP - NODE_BOX, 12.0, "звено между узлами — 12×2, как в egui-наборе");
    }

    /// Дуга `Starting`: 9 точек на радиусе 4.25 от центра, первая под углом
    /// −3π/4, последняя −π/4 (размах π/2 против часовой сверху).
    #[test]
    fn starting_arc_matches_anvil_ui() {
        let points = starting_arc_points(100.0, 50.0);
        assert_eq!(points.len(), 9);
        for (x, y) in &points {
            let d = ((x - 100.0).powi(2) + (y - 50.0).powi(2)).sqrt();
            assert!((d - NODE_RING_RADIUS).abs() < 1e-5, "точка на кольце: ({x}, {y})");
        }
        let first = points[0];
        let diag = NODE_RING_RADIUS * std::f32::consts::FRAC_PI_4.cos();
        assert!(
            (first.0 - (100.0 - diag)).abs() < 1e-5 && (first.1 - (50.0 - diag)).abs() < 1e-5,
            "старт дуги: {first:?}"
        );
        let last = points[8];
        assert!(
            (last.0 - (100.0 + diag)).abs() < 1e-5 && (last.1 - (50.0 - diag)).abs() < 1e-5,
            "конец дуги: {last:?}"
        );
    }

    /// Имена узлов цепочки на обоих языках: смысл не только цветом.
    #[test]
    fn chain_node_names_in_both_languages() {
        for (node, ru, en) in [
            (ChainNode::Running, "работает", "running"),
            (ChainNode::Stopped, "остановлен", "stopped"),
            (ChainNode::Crashed, "упал", "crashed"),
            (ChainNode::Starting, "запускается", "starting"),
        ] {
            assert_eq!(node.name(Lang::Ru), ru);
            assert_eq!(node.name(Lang::En), en);
        }
    }

    /// Имя чипа запущенного: имя + хвост через пробел, без хвоста — без пробела.
    #[test]
    fn running_chip_name_joins_label_and_tail() {
        assert_eq!(running_chip_name("Lantern", "2:14"), "Lantern 2:14");
        assert_eq!(running_chip_name("Lantern", ":18731"), "Lantern :18731");
        assert_eq!(running_chip_name("Lantern", ""), "Lantern");
    }

    #[test]
    fn constructors_keep_id_name_and_palette() {
        let p = palette();
        let mark = ItemMark::new(p, "svc-mark", "Anvil", Some(Accent::VIOLET), Icon::Hive, 28.0);
        assert_eq!(mark.element_id(), Some(ElementId::from("svc-mark")));
        assert_eq!(mark.accessible_name().as_deref(), Some("Anvil"));
        assert!(!mark.palette.dark, "палитра конструктора — переданная светлая, не запасная тёмная");
        assert_eq!(mark.accent, Some(Accent::VIOLET));
        assert_eq!(mark.icon, Icon::Hive);

        let chip = SourceChip::new(p, "src-chip", "установлена 0.4.0", "установлена").mono("0.4.0");
        assert_eq!(chip.accessible_name().as_deref(), Some("установлена 0.4.0"));
        assert_eq!(&*chip.word, "установлена");
        assert_eq!(chip.mono.as_deref(), Some("0.4.0"));
        let bare = SourceChip::new(p, "src-none", "не установлена", "не установлена").mono("");
        assert_eq!(bare.mono, None, "пустой моно-хвост — без хвоста");

        let run =
            RunningChip::new(p, "run-chip", "Lantern 2:14", Some(Accent::TEAL), Icon::Tiles, "Lantern").tail("2:14");
        assert_eq!(run.accessible_name().as_deref(), Some("Lantern 2:14"));
        assert_eq!(&*run.label, "Lantern");
        assert_eq!(&*run.tail, "2:14");

        let chain = Chain::new(p, "svc-chain", "2 из 4 работают", &[ChainNode::Running, ChainNode::Starting])
            .text("2 из 4 работают");
        assert_eq!(chain.nodes, vec![ChainNode::Running, ChainNode::Starting]);
        assert_eq!(&*chain.text, "2 из 4 работают");
    }

    #[test]
    fn decorative_variants_have_no_node() {
        let p = palette();
        let mark = ItemMark::decorative(p, None, Icon::Gamepad, 16.0);
        assert_eq!(mark.element_id(), None);
        assert_eq!(mark.accessible_name(), None);
        let chip = SourceChip::decorative(p, "сборка").mono("2353af9");
        assert_eq!(chip.element_id(), None);
        assert_eq!(chip.accessible_name(), None);
        assert_eq!(chip.mono.as_deref(), Some("2353af9"));
        let stack = MarkStack::decorative(p, &[(Some(Accent::VIOLET), Icon::Hive)], p.card);
        assert_eq!(stack.element_id(), None);
        assert_eq!(stack.marks.len(), 1);
        let chain = Chain::decorative(p, &[]).text("");
        assert_eq!(chain.element_id(), None);
        assert!(chain.nodes.is_empty(), "пустая цепочка допустима, как в egui-наборе");
    }

    /// Владельческое имя из `format!` без утечек — как у списка кнопок набора.
    #[test]
    fn owned_name_needs_no_leak() {
        let p = palette();
        let chip = {
            let dynamic = format!("установлена {}", "0.4.0");
            SourceChip::at(p, ElementId::named_usize("src-chip", 2), dynamic, "установлена")
        };
        assert_eq!(chip.accessible_name().as_deref(), Some("установлена 0.4.0"));
        assert_eq!(chip.element_id(), Some(ElementId::from(("src-chip", 2usize))));
    }

    #[test]
    #[should_panic(expected = "чип без имени для диктора")]
    fn empty_name_panics_in_release_too() {
        let _ = SourceChip::new(palette(), "empty-chip", "", "сборка");
    }

    #[test]
    #[should_panic(expected = "знак предмета с размером")]
    fn non_positive_mark_size_panics_in_release_too() {
        let _ = ItemMark::decorative(palette(), None, Icon::Hive, 0.0);
    }

    #[test]
    #[should_panic(expected = "чип источника без слова")]
    fn empty_source_word_panics_in_release_too() {
        let _ = SourceChip::decorative(palette(), "");
    }
}
