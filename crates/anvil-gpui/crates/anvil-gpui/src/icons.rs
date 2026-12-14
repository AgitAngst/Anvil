//! Значки набора для GPUI: те же 58 знаков, что рисует `anvil-ui`
//! (`crates/anvil-ui/src/icons.rs`), — сетка 24×24, линия 1.7 (не тоньше
//! 1.2 px при любом размере), размеры 16 / 17 / 18 / 22
//! (`docs/STYLE.md` §5, [`crate::sizes`]). Геометрия перенесена числами без
//! единой правки: те же точки, радиусы и шаги дуг, что в egui-наборе; сюда
//! значки приходят готовыми фигурами, а не шрифтом, поэтому выглядят одинаково
//! на любой системе и при любом масштабе.
//!
//! Подключение (делает интегратор): в `lib.rs` — `pub mod icons;`. Дальше:
//!
//! ```ignore
//! use anvil_gpui::icons::Icon;
//! use anvil_gpui::palette::Palette;
//! use gpui::px;
//!
//! // Элемент заданного размера и цвета палитры (цвет — любой токен Palette:
//! // Rgba превращается в Hsla, а в paint() — сразу в Background).
//! div().child(Icon::Gear.element(px(16.0), palette.text));
//! div().child(Icon::Gear.element(px(17.0), palette.weak));
//! div().child(anvil_gpui::icons::speaker(px(16.0), palette.text, 0.5, false));
//!
//! // Своя отрисовка в canvas:
//! canvas(|_, _, _| (), |bounds, (), window, _| {
//!     anvil_gpui::icons::paint(window, bounds, Icon::Gear, palette.text);
//! });
//! ```
//!
//! Значок — декоративный элемент: у элемента нет `id` и роли, в дерево
//! доступности он не попадает и остановкой Tab не является. Интерактивную
//! кнопку-значок собирает компонент кнопки (имя для диктора — её аргумент),
//! положив этот элемент внутрь.

use std::f32::consts::{PI, TAU};

use gpui::{Background, Bounds, Canvas, Hsla, Path, PathBuilder, Pixels, Styled, Window, canvas, point, px};

use crate::sizes;

/// Точка сетки 24×24: координаты как в `anvil-ui` (от 0 до 24, центр — 12, 12).
pub type GridPoint = (f32, f32);

/// Одна фигура значка в координатах сетки 24×24 — точная копия одной фигуры
/// egui-рисовки (`line`, `closed_line`, `circle_stroke`, `circle_filled`,
/// `rect_stroke`, `rect_filled`, `convex_polygon` в `anvil-ui`).
#[derive(Debug, Clone, PartialEq)]
pub enum IconShape {
    /// Ломаная; `closed` — замыкается отрезком к первой точке (`closed_line`).
    Stroke { points: Vec<GridPoint>, closed: bool },
    /// Залитый многоугольник (`convex_polygon` и ломаные-заливки).
    Fill { points: Vec<GridPoint> },
    /// Круг: обводка или заливка.
    Circle { cx: f32, cy: f32, r: f32, filled: bool },
    /// Прямоугольник со скруглением; `min`/`max` — углы в сетке, радиус — в сетке.
    RoundedRect { min: GridPoint, max: GridPoint, radius: f32, filled: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    ArrowDown,
    /// Стрелка назад со стержнем: «назад», «на Пульт».
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    /// Голова робота: бот.
    Bot,
    /// Ветка git.
    Branch,
    /// Точка и расходящиеся волны: служба, сервер как процесс.
    Broadcast,
    /// Облачко реплики: беседа, чат.
    Chat,
    Check,
    /// Галочка вверх — пара к [`Icon::ArrowDown`]: «выше», «свернуть».
    ChevronUp,
    Clock,
    Close,
    /// `</>`: открыть в редакторе.
    Code,
    Copy,
    /// Куб в перспективе: проект Godot (IQube).
    Cube,
    /// Игральный кубик: случайное значение (seed).
    Dice,
    Download,
    /// Четыре угла: вписать, во весь размер.
    Expand,
    /// Рамка со стрелкой из угла: ссылка открывает другое окно, программу или сайт.
    External,
    File,
    /// Кадр плёнки: видео, медиа. Знак FFMincer.
    Film,
    Folder,
    /// Геймпад: игра, проект Unity.
    Gamepad,
    Gear,
    /// Молоток: собрать.
    Hammer,
    /// Соты: ядро и шесть ячеек вокруг. Знак Anvil — центра, на котором держится остальное.
    Hive,
    Image,
    Info,
    /// Клавиатура: сочетания клавиш.
    Keyboard,
    /// Три слоя: стопка, библиотека.
    Layers,
    Lock,
    Minus,
    Moon,
    /// Три точки: ещё действия.
    More,
    /// Монитор: «как в системе».
    Monitor,
    /// Коробка: пакет, зависимость.
    Package,
    Pause,
    Pencil,
    /// Канцелярская кнопка: закрепить.
    Pin,
    Play,
    Plus,
    /// Стрелка вперёд: повторить отменённое.
    Redo,
    Refresh,
    /// Ракета: выпуск.
    Rocket,
    Save,
    Search,
    Server,
    /// Динамик с волнами: звук, громкость. Волны по уровню — [`speaker`].
    Speaker,
    /// Динамик с крестом вместо волн: без звука.
    SpeakerMuted,
    Stop,
    Sun,
    /// Мишень: полигон, стенд.
    Target,
    Terminal,
    /// Четыре плитки: каналы, сетка. Знак Tetrachrome.
    Tiles,
    Trash,
    /// Стрелка назад: отменить.
    Undo,
    Warning,
    /// Окно с заголовком: «к окну».
    Window,
}

impl Icon {
    /// Все значки набора — для витрины и выбора в программах.
    pub const ALL: [Icon; 58] = [
        Icon::ArrowDown,
        Icon::ArrowLeft,
        Icon::ArrowRight,
        Icon::ArrowUp,
        Icon::Bot,
        Icon::Branch,
        Icon::Broadcast,
        Icon::Chat,
        Icon::Check,
        Icon::ChevronUp,
        Icon::Clock,
        Icon::Close,
        Icon::Code,
        Icon::Copy,
        Icon::Cube,
        Icon::Dice,
        Icon::Download,
        Icon::Expand,
        Icon::External,
        Icon::File,
        Icon::Film,
        Icon::Folder,
        Icon::Gamepad,
        Icon::Gear,
        Icon::Hammer,
        Icon::Hive,
        Icon::Image,
        Icon::Info,
        Icon::Keyboard,
        Icon::Layers,
        Icon::Lock,
        Icon::Minus,
        Icon::Moon,
        Icon::More,
        Icon::Monitor,
        Icon::Package,
        Icon::Pause,
        Icon::Pencil,
        Icon::Pin,
        Icon::Play,
        Icon::Plus,
        Icon::Redo,
        Icon::Refresh,
        Icon::Rocket,
        Icon::Save,
        Icon::Search,
        Icon::Server,
        Icon::Speaker,
        Icon::SpeakerMuted,
        Icon::Stop,
        Icon::Sun,
        Icon::Target,
        Icon::Terminal,
        Icon::Tiles,
        Icon::Trash,
        Icon::Undo,
        Icon::Warning,
        Icon::Window,
    ];

    /// Стабильное имя значка (для витрины, отладки и тестов).
    pub fn name(self) -> &'static str {
        match self {
            Icon::ArrowDown => "arrow_down",
            Icon::ArrowLeft => "arrow_left",
            Icon::ArrowRight => "arrow_right",
            Icon::ArrowUp => "arrow_up",
            Icon::Bot => "bot",
            Icon::Branch => "branch",
            Icon::Broadcast => "broadcast",
            Icon::Chat => "chat",
            Icon::Check => "check",
            Icon::ChevronUp => "chevron_up",
            Icon::Clock => "clock",
            Icon::Close => "close",
            Icon::Code => "code",
            Icon::Copy => "copy",
            Icon::Cube => "cube",
            Icon::Dice => "dice",
            Icon::Download => "download",
            Icon::Expand => "expand",
            Icon::External => "external",
            Icon::File => "file",
            Icon::Film => "film",
            Icon::Folder => "folder",
            Icon::Gamepad => "gamepad",
            Icon::Gear => "gear",
            Icon::Hammer => "hammer",
            Icon::Hive => "hive",
            Icon::Image => "image",
            Icon::Info => "info",
            Icon::Keyboard => "keyboard",
            Icon::Layers => "layers",
            Icon::Lock => "lock",
            Icon::Minus => "minus",
            Icon::Moon => "moon",
            Icon::More => "more",
            Icon::Monitor => "monitor",
            Icon::Package => "package",
            Icon::Pause => "pause",
            Icon::Pencil => "pencil",
            Icon::Pin => "pin",
            Icon::Play => "play",
            Icon::Plus => "plus",
            Icon::Redo => "redo",
            Icon::Refresh => "refresh",
            Icon::Rocket => "rocket",
            Icon::Save => "save",
            Icon::Search => "search",
            Icon::Server => "server",
            Icon::Speaker => "speaker",
            Icon::SpeakerMuted => "speaker_muted",
            Icon::Stop => "stop",
            Icon::Sun => "sun",
            Icon::Target => "target",
            Icon::Terminal => "terminal",
            Icon::Tiles => "tiles",
            Icon::Trash => "trash",
            Icon::Undo => "undo",
            Icon::Warning => "warning",
            Icon::Window => "window",
        }
    }

    /// Фигуры значка в сетке 24×24 — те же точки, что рисует `anvil-ui`.
    pub fn geometry(self) -> Vec<IconShape> {
        geometry(self)
    }

    /// Элемент-значок заданного размера и цвета (цвет — токен палитры
    /// `Rgba`/`Hsla`). Размер обычно 16 / 17 / 18 / 22 ([`sizes`]).
    pub fn element(self, size: impl Into<Pixels>, color: impl Into<Hsla>) -> Canvas<()> {
        element_for_shapes(self.geometry(), self.name(), size.into(), color.into())
    }
}

/// Толщина линии значка заданного размера: 1.7 от сетки, но не тоньше 1.2 px —
/// то же, что `Stroke::new((1.7 * scale).max(1.2), …)` в `anvil-ui` и
/// [`sizes::ICON_STROKE`] / [`sizes::ICON_STROKE_MIN_PX`].
pub fn stroke_width(icon_size_px: f32) -> f32 {
    let width = sizes::ICON_STROKE * icon_size_px / sizes::ICON_GRID;
    if width > sizes::ICON_STROKE_MIN_PX { width } else { sizes::ICON_STROKE_MIN_PX }
}

/// Пути GPUI для значка в квадрате `bounds` (вписан по меньшей стороне и
/// отцентрован, как `shapes(rect, …)` в `anvil-ui`): обводки и заливки уже
/// превращены в контуры [`Path`], цвет применяет вызывающий (`paint_path`).
pub fn build_paths(bounds: Bounds<Pixels>, icon: Icon) -> Vec<Path> {
    paths_for_shapes(bounds, &icon.geometry(), icon.name())
}

/// Нарисовать значок в квадрате `bounds` цветом `color` — для `canvas` и
/// своей отрисовки в `paint` элемента. Цвет — токен палитры (`Rgba`/`Hsla`).
pub fn paint(window: &mut Window, bounds: Bounds<Pixels>, icon: Icon, color: impl Into<Background>) {
    let color: Background = color.into();
    for path in build_paths(bounds, icon) {
        window.paint_path(path, color);
    }
}

/// Элемент-значок заданного размера и цвета — то же, что [`Icon::element`].
pub fn element(icon: Icon, size: impl Into<Pixels>, color: impl Into<Hsla>) -> Canvas<()> {
    icon.element(size, color)
}

/// Динамик с волнами по уровню `level` (0..1): нет звука — ни одной, до трети —
/// одна, до двух третей — две, громче — три. `muted` — крест вместо волн.
/// [`Icon::Speaker`] — три волны, [`Icon::SpeakerMuted`] — крест.
pub fn speaker(size: impl Into<Pixels>, color: impl Into<Hsla>, level: f32, muted: bool) -> Canvas<()> {
    element_for_shapes(speaker_geometry(level, muted), "speaker", size.into(), color.into())
}

fn element_for_shapes(shapes: Vec<IconShape>, what: &'static str, size: Pixels, color: Hsla) -> Canvas<()> {
    canvas(
        move |_, _, _| (),
        move |bounds, _, window, _| {
            let color: Background = color.into();
            for path in paths_for_shapes(bounds, &shapes, what) {
                window.paint_path(path, color);
            }
        },
    )
    .size(size)
}

fn paths_for_shapes(bounds: Bounds<Pixels>, shapes: &[IconShape], what: &str) -> Vec<Path> {
    let side = bounds.size.width.min(bounds.size.height);
    let scale = f32::from(side) / sizes::ICON_GRID;
    let origin = bounds.center() - point(px(sizes::ICON_GRID / 2.0 * scale), px(sizes::ICON_GRID / 2.0 * scale));
    let at = |x: f32, y: f32| origin + point(px(x * scale), px(y * scale));
    let width = px(stroke_width(f32::from(side)));

    let mut out = Vec::with_capacity(shapes.len());
    for shape in shapes {
        let (points, filled, closed) = match shape {
            IconShape::Stroke { points, closed } => (points.clone(), false, *closed),
            IconShape::Fill { points } => (points.clone(), true, true),
            IconShape::Circle { cx, cy, r, filled } => (circle_points(*cx, *cy, *r, 48), *filled, true),
            IconShape::RoundedRect { min, max, radius, filled } => {
                (rounded_rect_points(*min, *max, *radius), *filled, true)
            }
        };
        if points.len() < 2 {
            continue;
        }
        let mut builder = if filled { PathBuilder::fill() } else { PathBuilder::stroke(width) };
        builder.move_to(at(points[0].0, points[0].1));
        for &(x, y) in &points[1..] {
            builder.line_to(at(x, y));
        }
        if closed {
            builder.close();
        }
        out.push(builder.build().unwrap_or_else(|e| panic!("значок {what}: путь не собрался: {e}")));
    }
    out
}

/// Точки дуги как в `anvil-ui`: `steps` отрезков от `from` до `to` включительно.
fn arc_points(cx: f32, cy: f32, r: f32, from: f32, to: f32, steps: usize) -> Vec<GridPoint> {
    (0..=steps)
        .map(|i| {
            let a = from + (to - from) * i as f32 / steps as f32;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

/// Дуга замыкающим вызовом `arc` в `anvil-ui`: шагов по длине дуги, не меньше 6.
fn arc(cx: f32, cy: f32, r: f32, from: f32, to: f32) -> Vec<GridPoint> {
    let steps = ((to - from).abs() * r).ceil().max(6.0) as usize;
    arc_points(cx, cy, r, from, to, steps)
}

fn circle_points(cx: f32, cy: f32, r: f32, steps: usize) -> Vec<GridPoint> {
    arc_points(cx, cy, r, 0.0, TAU, steps)
}

/// Периметр скруглённого прямоугольника: углы — дуги по 6 отрезков, как рисует
/// `rect_stroke`/`rect_filled` в egui. Радиус больше половины стороны
/// зажимается, как это делает egui.
fn rounded_rect_points(min: GridPoint, max: GridPoint, radius: f32) -> Vec<GridPoint> {
    let half = ((max.0 - min.0).min(max.1 - min.1) / 2.0).max(0.0);
    let r = radius.min(half);
    if r <= 0.0 {
        return vec![min, (max.0, min.1), max, (min.0, max.1)];
    }
    let (x1, y1) = min;
    let (x2, y2) = max;
    let mut points = Vec::new();
    points.extend(arc_points(x2 - r, y1 + r, r, -PI / 2.0, 0.0, 6));
    points.extend(arc_points(x2 - r, y2 - r, r, 0.0, PI / 2.0, 6).into_iter().skip(1));
    points.extend(arc_points(x1 + r, y2 - r, r, PI / 2.0, PI, 6).into_iter().skip(1));
    points.extend(arc_points(x1 + r, y1 + r, r, PI, 1.5 * PI, 6).into_iter().skip(1));
    points
}

fn stroke(points: Vec<GridPoint>) -> IconShape {
    IconShape::Stroke { points, closed: false }
}

fn stroke_closed(points: Vec<GridPoint>) -> IconShape {
    IconShape::Stroke { points, closed: true }
}

fn fill(points: Vec<GridPoint>) -> IconShape {
    IconShape::Fill { points }
}

fn circle(cx: f32, cy: f32, r: f32, filled: bool) -> IconShape {
    IconShape::Circle { cx, cy, r, filled }
}

fn rrect(x1: f32, y1: f32, x2: f32, y2: f32, radius: f32, filled: bool) -> IconShape {
    IconShape::RoundedRect { min: (x1, y1), max: (x2, y2), radius, filled }
}

/// Фигуры значка в сетке 24×24. Координаты, радиусы и шаги дуг повторяют
/// `shapes()` в `anvil-ui` один в один (там фигуры egui, здесь — [`IconShape`]).
fn geometry(icon: Icon) -> Vec<IconShape> {
    match icon {
        Icon::ArrowDown => vec![stroke(vec![(6.0, 9.5), (12.0, 15.5), (18.0, 9.5)])],
        Icon::ArrowLeft => {
            vec![stroke(vec![(19.0, 12.0), (5.5, 12.0)]), stroke(vec![(11.0, 6.5), (5.5, 12.0), (11.0, 17.5)])]
        }
        Icon::ArrowRight => vec![stroke(vec![(9.5, 6.0), (15.5, 12.0), (9.5, 18.0)])],
        Icon::ArrowUp => {
            vec![stroke(vec![(12.0, 19.0), (12.0, 5.5)]), stroke(vec![(6.5, 11.0), (12.0, 5.5), (17.5, 11.0)])]
        }
        Icon::Bot => {
            let mut shapes = vec![
                rrect(5.0, 8.0, 19.0, 19.0, 3.0, false),
                stroke(vec![(12.0, 8.0), (12.0, 5.3)]),
                stroke(vec![(2.8, 12.0), (2.8, 15.0)]),
                stroke(vec![(21.2, 12.0), (21.2, 15.0)]),
            ];
            for (x, y) in [(12.0, 4.2), (9.5, 13.3), (14.5, 13.3)] {
                shapes.push(circle(x, y, 1.3, true));
            }
            shapes
        }
        Icon::Branch => vec![
            circle(7.0, 5.5, 2.2, false),
            circle(7.0, 18.5, 2.2, false),
            circle(17.0, 7.5, 2.2, false),
            stroke(vec![(7.0, 7.7), (7.0, 16.3)]),
            stroke(vec![(17.0, 9.7), (17.0, 11.0), (15.0, 13.5), (9.0, 14.5), (7.0, 16.3)]),
        ],
        Icon::Broadcast => {
            // Две пары дуг вокруг точки: ближние радиусом 4.5, дальние — 8.
            vec![
                stroke(arc(12.0, 12.0, 4.5, 0.75 * PI, 1.25 * PI)),
                stroke(arc(12.0, 12.0, 4.5, -0.25 * PI, 0.25 * PI)),
                stroke(arc(12.0, 12.0, 8.0, 0.7778 * PI, 1.2222 * PI)),
                stroke(arc(12.0, 12.0, 8.0, -0.2222 * PI, 0.2222 * PI)),
                circle(12.0, 12.0, 1.8, true),
            ]
        }
        Icon::Chat => {
            // Скруглённое облачко с хвостиком внизу слева.
            let corner = |cx: f32, cy: f32, from: f32| arc_points(cx, cy, 3.0, from, from + PI / 2.0, 6);
            let mut points: Vec<GridPoint> = Vec::new();
            points.extend(corner(7.0, 7.5, PI));
            points.extend(corner(17.0, 7.5, 1.5 * PI));
            points.extend(corner(17.0, 13.5, 0.0));
            points.push((11.0, 16.5));
            points.push((6.5, 20.0));
            points.push((7.0, 16.5));
            points.extend(corner(7.0, 13.5, PI / 2.0).into_iter().skip(1));
            vec![stroke_closed(points)]
        }
        Icon::Check => vec![stroke(vec![(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)])],
        Icon::ChevronUp => vec![stroke(vec![(6.0, 14.5), (12.0, 8.5), (18.0, 14.5)])],
        Icon::Clock => vec![circle(12.0, 12.0, 8.0, false), stroke(vec![(12.0, 7.5), (12.0, 12.0), (15.0, 14.0)])],
        Icon::Close => vec![stroke(vec![(6.5, 6.5), (17.5, 17.5)]), stroke(vec![(17.5, 6.5), (6.5, 17.5)])],
        Icon::Code => vec![
            stroke(vec![(8.0, 7.0), (3.5, 12.0), (8.0, 17.0)]),
            stroke(vec![(16.0, 7.0), (20.5, 12.0), (16.0, 17.0)]),
            stroke(vec![(13.5, 5.0), (10.5, 19.0)]),
        ],
        Icon::Copy => vec![rrect(8.5, 8.5, 19.0, 19.0, 2.0, false), stroke(vec![(5.0, 15.0), (5.0, 5.0), (15.0, 5.0)])],
        Icon::Cube => vec![
            stroke_closed(vec![(4.0, 8.0), (16.0, 8.0), (16.0, 20.0), (4.0, 20.0)]),
            stroke(vec![(4.0, 8.0), (8.0, 4.0), (20.0, 4.0), (20.0, 16.0), (16.0, 20.0)]),
            stroke(vec![(16.0, 8.0), (20.0, 4.0)]),
        ],
        Icon::Dice => {
            // Грань «пять»: точки крупнее обычных, чтобы и в 16 px оставались точками.
            let mut shapes = vec![rrect(4.0, 4.0, 20.0, 20.0, 3.5, false)];
            for (x, y) in [(8.6, 8.6), (15.4, 8.6), (12.0, 12.0), (8.6, 15.4), (15.4, 15.4)] {
                shapes.push(circle(x, y, 1.5, true));
            }
            shapes
        }
        Icon::Download => vec![
            stroke(vec![(12.0, 4.5), (12.0, 15.5)]),
            stroke(vec![(7.5, 11.0), (12.0, 15.5), (16.5, 11.0)]),
            stroke(vec![(5.5, 19.5), (18.5, 19.5)]),
        ],
        Icon::Expand => vec![
            stroke(vec![(4.0, 9.0), (4.0, 4.0), (9.0, 4.0)]),
            stroke(vec![(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)]),
            stroke(vec![(20.0, 15.0), (20.0, 20.0), (15.0, 20.0)]),
            stroke(vec![(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)]),
        ],
        Icon::External => {
            // Рамка открыта в правом верхнем углу, оттуда выходит стрелка.
            vec![
                stroke(vec![(18.0, 14.0), (18.0, 20.0), (4.0, 20.0), (4.0, 6.0), (10.0, 6.0)]),
                stroke(vec![(14.0, 4.0), (20.0, 4.0), (20.0, 10.0)]),
                stroke(vec![(20.0, 4.0), (11.0, 13.0)]),
            ]
        }
        Icon::File => vec![
            stroke_closed(vec![(7.0, 4.0), (14.0, 4.0), (18.0, 8.0), (18.0, 20.0), (7.0, 20.0)]),
            stroke(vec![(14.0, 4.0), (14.0, 8.0), (18.0, 8.0)]),
        ],
        Icon::Film => {
            let mut shapes = vec![
                rrect(4.0, 3.5, 20.0, 20.5, 2.0, false),
                stroke(vec![(8.0, 3.5), (8.0, 20.5)]),
                stroke(vec![(16.0, 3.5), (16.0, 20.5)]),
            ];
            for y in [8.0, 12.0, 16.0] {
                shapes.push(stroke(vec![(4.0, y), (8.0, y)]));
                shapes.push(stroke(vec![(16.0, y), (20.0, y)]));
            }
            shapes
        }
        Icon::Folder => vec![stroke(vec![
            (3.5, 7.0),
            (3.5, 18.5),
            (20.5, 18.5),
            (20.5, 8.5),
            (11.5, 8.5),
            (9.5, 6.0),
            (3.5, 6.0),
            (3.5, 7.0),
        ])],
        Icon::Gamepad => {
            // Корпус — «стадион» 9 × 9 с полукругами по бокам; слева крестовина, справа две кнопки.
            let mut points: Vec<GridPoint> = Vec::new();
            points.extend(arc_points(16.5, 12.5, 4.5, -PI / 2.0, PI / 2.0, 12));
            points.extend(arc_points(7.5, 12.5, 4.5, PI / 2.0, 1.5 * PI, 12));
            vec![
                stroke_closed(points),
                stroke(vec![(7.5, 10.8), (7.5, 14.2)]),
                stroke(vec![(5.8, 12.5), (9.2, 12.5)]),
                circle(15.5, 11.3, 1.1, true),
                circle(17.5, 13.7, 1.1, true),
            ]
        }
        Icon::Gear => {
            let mut points = Vec::new();
            for i in 0..=48 {
                let a = i as f32 / 48.0 * TAU;
                let tooth = ((a * 8.0 / TAU).fract() - 0.5).abs() < 0.25;
                let r = if tooth { 8.5 } else { 6.6 };
                points.push((12.0 + r * a.cos(), 12.0 + r * a.sin()));
            }
            vec![circle(12.0, 12.0, 3.0, false), stroke(points)]
        }
        Icon::Hammer => {
            // Рукоять по диагонали, боёк залит поперёк неё.
            let (cx, cy) = (15.0, 9.0);
            let u = (0.707, 0.707); // вдоль бойка
            let v = (0.707, -0.707); // вдоль рукояти
            let corner = |a: f32, b: f32| (cx + u.0 * a + v.0 * b, cy + u.1 * a + v.1 * b);
            let head =
                vec![corner(-6.5, -2.8), corner(4.5, -2.8), corner(6.5, 0.0), corner(4.5, 2.8), corner(-6.5, 2.8)];
            vec![stroke(vec![(4.5, 19.5), (13.0, 11.0)]), fill(head)]
        }
        Icon::Hive => {
            // Ядро и шесть ячеек вокруг с зазором: залитые шестиугольники остриём вверх.
            let hexagon = |cx: f32, cy: f32, r: f32| {
                (0..6)
                    .map(|k| {
                        let a = (-90.0 + 60.0 * k as f32).to_radians();
                        (cx + r * a.cos(), cy + r * a.sin())
                    })
                    .collect()
            };
            let mut shapes = vec![fill(hexagon(12.0, 12.0, 3.6))];
            for k in 0..6 {
                let a = (60.0 * k as f32).to_radians();
                shapes.push(fill(hexagon(12.0 + 6.4 * a.cos(), 12.0 + 6.4 * a.sin(), 2.6)));
            }
            shapes
        }
        Icon::Image => vec![
            rrect(3.5, 5.0, 20.5, 19.0, 2.0, false),
            circle(8.5, 9.5, 1.6, true),
            stroke(vec![(4.0, 17.0), (9.5, 12.0), (13.0, 15.0), (15.5, 12.5), (20.0, 17.0)]),
        ],
        Icon::Info => {
            vec![circle(12.0, 12.0, 8.5, false), stroke(vec![(12.0, 11.0), (12.0, 16.5)]), circle(12.0, 7.8, 1.2, true)]
        }
        Icon::Keyboard => {
            // Корпус, ряд клавиш точками и пробел.
            let mut shapes = vec![rrect(2.5, 6.0, 21.5, 18.0, 2.0, false)];
            for x in [6.5, 10.2, 13.8, 17.5] {
                shapes.push(circle(x, 10.0, 1.1, true));
            }
            shapes.push(stroke(vec![(7.5, 14.0), (16.5, 14.0)]));
            shapes
        }
        Icon::Layers => vec![
            stroke_closed(vec![(12.0, 4.0), (20.5, 8.5), (12.0, 13.0), (3.5, 8.5)]),
            stroke(vec![(3.5, 12.5), (12.0, 17.0), (20.5, 12.5)]),
            stroke(vec![(3.5, 16.0), (12.0, 20.5), (20.5, 16.0)]),
        ],
        Icon::Lock => vec![
            IconShape::RoundedRect { min: (5.5, 10.5), max: (18.5, 20.5), radius: 2.5, filled: true },
            stroke(arc(12.0, 10.5, 4.0, PI, TAU)),
        ],
        Icon::Minus => vec![stroke(vec![(5.0, 12.0), (19.0, 12.0)])],
        Icon::Moon => {
            // Серп: дуга большого круга снаружи малого и дуга малого внутри большого.
            let (big, small) = ((12.0, 12.0, 8.0), (16.5, 7.5, 6.5));
            let inside = |(x, y): GridPoint, (cx, cy, r): (f32, f32, f32)| (x - cx).hypot(y - cy) < r;
            let ring = |(cx, cy, r): (f32, f32, f32)| arc_points(cx, cy, r, 0.0, TAU, 96);
            let outer = ring(big);
            let start =
                (0..outer.len()).find(|&i| inside(outer[i], small) && !inside(outer[(i + 1) % outer.len()], small));
            let mut points: Vec<GridPoint> = Vec::new();
            if let Some(start) = start {
                points = (1..outer.len())
                    .map(|k| outer[(start + k) % outer.len()])
                    .take_while(|&pt| !inside(pt, small))
                    .collect();
                let inner = ring(small);
                let from = (0..inner.len())
                    .find(|&i| inside(inner[i], big) && !inside(inner[(i + inner.len() - 1) % inner.len()], big));
                if let Some(from) = from {
                    let moon_arc: Vec<GridPoint> = (0..inner.len())
                        .map(|k| inner[(from + k) % inner.len()])
                        .take_while(|&pt| inside(pt, big))
                        .collect();
                    points.extend(moon_arc.into_iter().rev());
                }
            }
            vec![stroke_closed(points)]
        }
        Icon::More => {
            let mut shapes = Vec::new();
            for x in [5.5, 12.0, 18.5] {
                shapes.push(circle(x, 12.0, 1.8, true));
            }
            shapes
        }
        Icon::Monitor => vec![
            rrect(3.5, 4.5, 20.5, 16.0, 2.0, false),
            stroke(vec![(12.0, 16.0), (12.0, 19.5)]),
            stroke(vec![(8.0, 19.5), (16.0, 19.5)]),
        ],
        Icon::Package => vec![
            stroke_closed(vec![(12.0, 3.5), (20.0, 7.5), (20.0, 16.5), (12.0, 20.5), (4.0, 16.5), (4.0, 7.5)]),
            stroke(vec![(4.0, 7.5), (12.0, 11.5), (20.0, 7.5)]),
            stroke(vec![(12.0, 11.5), (12.0, 20.5)]),
        ],
        Icon::Pause => vec![
            IconShape::RoundedRect { min: (7.0, 5.5), max: (10.5, 18.5), radius: 1.0, filled: true },
            IconShape::RoundedRect { min: (13.5, 5.5), max: (17.0, 18.5), radius: 1.0, filled: true },
        ],
        Icon::Pencil => vec![
            stroke(vec![(5.0, 19.0), (6.0, 15.0), (16.0, 5.0), (19.0, 8.0), (9.0, 18.0), (5.0, 19.0)]),
            stroke(vec![(14.0, 7.0), (17.0, 10.0)]),
        ],
        Icon::Pin => vec![
            stroke(vec![(8.5, 4.0), (15.5, 4.0)]),
            stroke(vec![(10.0, 4.0), (10.0, 9.5), (7.0, 13.0), (17.0, 13.0), (14.0, 9.5), (14.0, 4.0)]),
            stroke(vec![(12.0, 13.0), (12.0, 20.5)]),
        ],
        Icon::Play => vec![fill(vec![(8.0, 5.5), (18.5, 12.0), (8.0, 18.5)])],
        Icon::Plus => vec![stroke(vec![(12.0, 5.0), (12.0, 19.0)]), stroke(vec![(5.0, 12.0), (19.0, 12.0)])],
        Icon::Redo => {
            let mut points = vec![(19.5, 9.5), (10.0, 9.5)];
            points.extend(arc_points(10.0, 14.0, 4.5, -PI / 2.0, -1.5 * PI, 10));
            points.push((15.0, 18.5));
            vec![stroke(vec![(15.5, 5.5), (19.5, 9.5), (15.5, 13.5)]), stroke(points)]
        }
        Icon::Refresh => vec![
            stroke(arc(12.0, 12.0, 7.0, -0.35 * PI, 1.35 * PI)),
            stroke(vec![(15.5, 3.8), (17.8, 6.2), (14.6, 7.6)]),
        ],
        Icon::Rocket => vec![
            stroke_closed(vec![(12.0, 3.0), (15.5, 7.5), (15.5, 15.0), (8.5, 15.0), (8.5, 7.5)]),
            stroke(vec![(8.5, 11.5), (5.5, 15.0), (5.5, 17.5), (8.5, 15.0)]),
            stroke(vec![(15.5, 11.5), (18.5, 15.0), (18.5, 17.5), (15.5, 15.0)]),
            stroke(vec![(10.5, 17.5), (12.0, 21.0), (13.5, 17.5)]),
            circle(12.0, 9.5, 1.4, false),
        ],
        Icon::Save => vec![
            stroke_closed(vec![(4.5, 4.5), (16.5, 4.5), (19.5, 7.5), (19.5, 19.5), (4.5, 19.5)]),
            rrect(8.0, 4.5, 15.0, 9.0, 0.5, false),
            rrect(7.5, 13.0, 16.5, 19.5, 0.5, false),
        ],
        Icon::Search => vec![circle(10.5, 10.5, 6.0, false), stroke(vec![(15.0, 15.0), (20.0, 20.0)])],
        Icon::Server => {
            let mut shapes = Vec::new();
            for top in [4.5, 13.0] {
                shapes.push(rrect(4.5, top, 19.5, top + 6.5, 1.5, false));
                shapes.push(circle(8.0, top + 3.25, 1.1, true));
            }
            shapes
        }
        Icon::Speaker => speaker_geometry(1.0, false),
        Icon::SpeakerMuted => speaker_geometry(1.0, true),
        Icon::Stop => vec![IconShape::RoundedRect { min: (6.5, 6.5), max: (17.5, 17.5), radius: 2.0, filled: true }],
        Icon::Sun => {
            let mut shapes = vec![circle(12.0, 12.0, 4.0, false)];
            for i in 0..8 {
                let a = i as f32 / 8.0 * TAU;
                let (s, c) = a.sin_cos();
                shapes.push(stroke(vec![(12.0 + 6.8 * c, 12.0 + 6.8 * s), (12.0 + 9.2 * c, 12.0 + 9.2 * s)]));
            }
            shapes
        }
        Icon::Target => {
            vec![circle(12.0, 12.0, 8.5, false), circle(12.0, 12.0, 5.0, false), circle(12.0, 12.0, 1.6, true)]
        }
        Icon::Terminal => vec![
            rrect(3.5, 5.0, 20.5, 19.0, 2.0, false),
            stroke(vec![(7.0, 9.5), (10.0, 12.0), (7.0, 14.5)]),
            stroke(vec![(12.0, 15.0), (16.5, 15.0)]),
        ],
        Icon::Tiles => {
            let mut shapes = Vec::new();
            for (x, y) in [(4.5, 4.5), (13.0, 4.5), (4.5, 13.0), (13.0, 13.0)] {
                shapes.push(IconShape::RoundedRect { min: (x, y), max: (x + 6.5, y + 6.5), radius: 1.6, filled: true });
            }
            shapes
        }
        Icon::Trash => vec![
            stroke(vec![(4.5, 7.0), (19.5, 7.0)]),
            stroke(vec![(9.5, 7.0), (10.0, 4.5), (14.0, 4.5), (14.5, 7.0)]),
            stroke(vec![(6.5, 7.0), (7.5, 19.5), (16.5, 19.5), (17.5, 7.0)]),
            stroke(vec![(10.5, 10.5), (10.5, 16.5)]),
            stroke(vec![(13.5, 10.5), (13.5, 16.5)]),
        ],
        Icon::Undo => {
            let mut points = vec![(4.5, 9.5), (14.0, 9.5)];
            points.extend(arc_points(14.0, 14.0, 4.5, -PI / 2.0, PI / 2.0, 10));
            points.push((9.0, 18.5));
            vec![stroke(vec![(8.5, 5.5), (4.5, 9.5), (8.5, 13.5)]), stroke(points)]
        }
        Icon::Warning => vec![
            stroke_closed(vec![(12.0, 3.5), (21.0, 19.5), (3.0, 19.5)]),
            stroke(vec![(12.0, 9.5), (12.0, 14.0)]),
            circle(12.0, 16.8, 1.1, true),
        ],
        Icon::Window => vec![rrect(3.5, 5.0, 20.5, 19.0, 2.0, false), stroke(vec![(3.5, 9.5), (20.5, 9.5)])],
    }
}

fn speaker_geometry(level: f32, muted: bool) -> Vec<IconShape> {
    let body = vec![(3.0, 9.0), (7.0, 9.0), (12.0, 5.0), (12.0, 19.0), (7.0, 15.0), (3.0, 15.0)];
    let mut out = vec![stroke_closed(body)];
    if muted {
        out.push(stroke(vec![(15.5, 9.5), (20.5, 14.5)]));
        out.push(stroke(vec![(20.5, 9.5), (15.5, 14.5)]));
        return out;
    }
    let waves = match level {
        l if l <= 0.0 => 0,
        l if l <= 0.33 => 1,
        l if l <= 0.66 => 2,
        _ => 3,
    };
    for i in 0..waves {
        let r = 3.5 + i as f32 * 3.0;
        out.push(stroke(arc_points(12.0, 12.0, r, -0.9, 0.9, 12)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Rgba, size};

    fn square(side: f32) -> Bounds<Pixels> {
        Bounds { origin: point(px(0.0), px(0.0)), size: size(px(side), px(side)) }
    }

    fn all_points(icon: Icon) -> Vec<GridPoint> {
        let mut out = Vec::new();
        for shape in icon.geometry() {
            match shape {
                IconShape::Stroke { points, .. } | IconShape::Fill { points } => out.extend(points),
                IconShape::Circle { cx, cy, r, .. } => {
                    out.push((cx - r, cy - r));
                    out.push((cx + r, cy + r));
                }
                IconShape::RoundedRect { min, max, .. } => {
                    out.push(min);
                    out.push(max);
                }
            }
        }
        out
    }

    #[test]
    fn all_58_present_with_stable_names() {
        const NAMES: [&str; 58] = [
            "arrow_down",
            "arrow_left",
            "arrow_right",
            "arrow_up",
            "bot",
            "branch",
            "broadcast",
            "chat",
            "check",
            "chevron_up",
            "clock",
            "close",
            "code",
            "copy",
            "cube",
            "dice",
            "download",
            "expand",
            "external",
            "file",
            "film",
            "folder",
            "gamepad",
            "gear",
            "hammer",
            "hive",
            "image",
            "info",
            "keyboard",
            "layers",
            "lock",
            "minus",
            "moon",
            "more",
            "monitor",
            "package",
            "pause",
            "pencil",
            "pin",
            "play",
            "plus",
            "redo",
            "refresh",
            "rocket",
            "save",
            "search",
            "server",
            "speaker",
            "speaker_muted",
            "stop",
            "sun",
            "target",
            "terminal",
            "tiles",
            "trash",
            "undo",
            "warning",
            "window",
        ];
        assert_eq!(Icon::ALL.len(), 58);
        let names: Vec<&str> = Icon::ALL.iter().map(|icon| icon.name()).collect();
        assert_eq!(names, NAMES);
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 58, "имена значков должны быть уникальны");
    }

    #[test]
    fn every_icon_has_geometry_inside_the_grid() {
        for icon in Icon::ALL {
            let shapes = icon.geometry();
            assert!(!shapes.is_empty(), "{}: нет фигур", icon.name());
            for (x, y) in all_points(icon) {
                assert!(x.is_finite() && y.is_finite(), "{}: не конечная точка", icon.name());
                assert!(
                    (-0.001..=24.001).contains(&x) && (-0.001..=24.001).contains(&y),
                    "{}: точка ({x}, {y}) вышла за сетку 24×24",
                    icon.name()
                );
            }
        }
    }

    /// Каждая фигура превращается ровно в один путь GPUI — на 16 px, на сетке
    /// 24 и в неквадратном квадрате (масштаб — по меньшей стороне).
    #[test]
    fn every_shape_builds_a_path() {
        for icon in Icon::ALL {
            for side in [16.0_f32, 22.0, 24.0] {
                let paths = build_paths(square(side), icon);
                assert_eq!(paths.len(), icon.geometry().len(), "{} при {side} px", icon.name());
                assert!(!paths.is_empty(), "{} при {side} px", icon.name());
            }
            let wide = Bounds { origin: point(px(0.0), px(0.0)), size: size(px(48.0), px(16.0)) };
            assert_eq!(build_paths(wide, icon).len(), icon.geometry().len(), "{} в 48×16", icon.name());
        }
    }

    #[test]
    fn stroke_width_scales_and_never_drops_below_the_floor() {
        assert!((stroke_width(24.0) - 1.7).abs() < 1e-6, "stroke_width(24) = {}", stroke_width(24.0));
        assert!((stroke_width(48.0) - 3.4).abs() < 1e-6, "stroke_width(48) = {}", stroke_width(48.0));
        // 1.7 × 16/24 = 1.13 — ниже пола 1.2, линия не тоньше.
        assert!((stroke_width(16.0) - sizes::ICON_STROKE_MIN_PX).abs() < f32::EPSILON);
        assert!((stroke_width(8.0) - sizes::ICON_STROKE_MIN_PX).abs() < f32::EPSILON);
    }

    /// Геометрия совпадает с egui-набором на характерных значках.
    #[test]
    fn geometry_matches_anvil_ui() {
        assert_eq!(
            Icon::Check.geometry(),
            vec![IconShape::Stroke { points: vec![(5.0, 12.5), (10.0, 17.5), (19.5, 7.0)], closed: false }]
        );
        assert_eq!(
            Icon::Play.geometry(),
            vec![IconShape::Fill { points: vec![(8.0, 5.5), (18.5, 12.0), (8.0, 18.5)] }]
        );
        // Hive: ядро и шесть ячеек — семь залитых шестиугольников.
        let hive = Icon::Hive.geometry();
        assert_eq!(hive.len(), 7);
        for shape in &hive {
            match shape {
                IconShape::Fill { points } => assert_eq!(points.len(), 6),
                other => panic!("Hive: ожидалась заливка, получено {other:?}"),
            }
        }
        // Tiles: четыре залитых квадрата 6.5×6.5 со скруглением 1.6.
        let tiles = Icon::Tiles.geometry();
        assert_eq!(tiles.len(), 4);
        for shape in &tiles {
            match shape {
                IconShape::RoundedRect { min, max, radius, filled } => {
                    assert!(*filled && (*radius - 1.6).abs() < f32::EPSILON);
                    assert!((max.0 - min.0 - 6.5).abs() < f32::EPSILON);
                    assert!((max.1 - min.1 - 6.5).abs() < f32::EPSILON);
                }
                other => panic!("Tiles: ожидался скруглённый прямоугольник, получено {other:?}"),
            }
        }
        // More: три залитые точки радиусом 1.8 на y=12.
        assert_eq!(
            Icon::More.geometry(),
            vec![
                IconShape::Circle { cx: 5.5, cy: 12.0, r: 1.8, filled: true },
                IconShape::Circle { cx: 12.0, cy: 12.0, r: 1.8, filled: true },
                IconShape::Circle { cx: 18.5, cy: 12.0, r: 1.8, filled: true },
            ]
        );
    }

    #[test]
    fn speaker_waves_follow_the_level() {
        assert_eq!(speaker_geometry(0.0, false).len(), 1, "уровень 0 — без волн");
        assert_eq!(speaker_geometry(0.33, false).len(), 2, "до трети — одна волна");
        assert_eq!(speaker_geometry(0.66, false).len(), 3, "до двух третей — две волны");
        assert_eq!(speaker_geometry(1.0, false).len(), 4, "громче — три волны");
        assert_eq!(speaker_geometry(1.0, true).len(), 3, "без звука — корпус и крест");
        assert_eq!(Icon::Speaker.geometry(), speaker_geometry(1.0, false));
        assert_eq!(Icon::SpeakerMuted.geometry(), speaker_geometry(1.0, true));
    }

    #[test]
    fn moon_is_a_closed_stroke_inside_the_grid() {
        let moon = Icon::Moon.geometry();
        assert_eq!(moon.len(), 1);
        match &moon[0] {
            IconShape::Stroke { points, closed } => {
                assert!(*closed);
                assert!(points.len() > 20, "серп должен состоять из двух дуг, точек {}", points.len());
            }
            other => panic!("Moon: ожидалась обводка, получено {other:?}"),
        }
    }

    #[test]
    fn element_accepts_palette_color_and_size() {
        let red = Rgba { r: 1.0, g: 0.0, b: 0.0, a: 1.0 };
        let _element = Icon::Play.element(px(sizes::ICON_IN_CONTROL), red);
        let _element = element(Icon::Gear, sizes::ICON_BUTTON, red);
        let _element = speaker(px(sizes::ICON_IN_BANNER), Hsla::from(red), 0.5, false);
    }
}
