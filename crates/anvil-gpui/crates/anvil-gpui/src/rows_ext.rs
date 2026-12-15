//! Расширение строки списка для окна выбора программы: ведущий слот растрового
//! значка, вторая строка статуса, правый рельс «цифра · маска · шеврон» и
//! варианты поверхности (группированная строка с inset, отдельная карточка с
//! кромкой). Числа и цвета — те же, что у `rows_ext` в `anvil-ui`
//! (`crates/anvil-ui/src/rows_ext.rs` на ревизии кита `2786f82`, потребителя —
//! программы выбора): резерв справа 14, слоты шеврона 28, маски 32 и цифры 20,
//! зазоры 4 между зонами и 8 до текста, глиф маски 19, шеврона 16, слот
//! значка 28/44 с боксом 24/38, высоты 52/80 (компактно/крупно — плотности
//! `RowDensity` окна выбора программы), центр полоски выбранного со
//! смещением 4 у групповых строк и карточек.
//!
//! Это не отдельный компонент, а надстройка над
//! [`ListRow`](crate::rows::ListRow): типы, геометрия и своя отрисовка маски
//! живут здесь, а рендер и семантика — в ядре строки (`ListRow::render`).
//! Строка без единого вызова отсюда рисуется ровно как раньше: все поля
//! расширения по умолчанию выключены, существующий API не меняется.
//!
//! Чем GPUI-вариант осознанно отличается от egui-образца:
//!
//! - Зоны рельса и значка — вложенные `div` со своей ролью, именем и
//!   действием доступности, но **без своей остановки Tab и без фокуса**:
//!   клик по ним не уводит фокус со строки (требование постановки), а
//!   клавиатурный путь к маске — сочетание вызывающего (в программе выбора
//!   Alt+цифра), диктору действие доступно по имени зоны.
//!   Остановку Tab зоны не получают именно поэтому; узел без фокуса в дереве
//!   остаётся, как у отключённой кнопки набора.
//! - Паттерны диктора по зонам (проверено живым стендом на Windows):
//!   маска и значок — `Button` с Invoke; шеврон — `Button` с состоянием
//!   `expanded`, на Windows это ExpandCollapsePattern (Expand/Collapse зовут
//!   тот же обработчик, что клик; диктор шлёт Expand только свёрнутому, а
//!   Collapse — только раскрытому, поэтому обработчик-переключатель
//!   вызывающего срабатывает верно). С `aria_selected` шеврон не отдавал
//!   на Windows ни Invoke, ни Toggle: accesskit исключает invocable при
//!   выбранности — поэтому состояние раскрытия несёт `expanded`, как у
//!   `select` набора.
//! - Зона без обработчика, выключенная маска и зоны на отключённой строке
//!   роль `Button` **не получают**: GPUI 0.3 не даёт задать `aria-disabled`
//!   (в его `AriaProperties` поля disabled нет), а роль кнопки без действия
//!   диктор объявил бы рабочей. Такие зоны — только видимый глиф с
//!   подсказкой; их смысл для диктора несёт имя строки.
//! - Клик по зоне останавливает распространение на отпускании мыши
//!   (`stop_propagation` в обработчике MouseUp зоны, всплывающая фаза идёт
//!   от вложенного к родителю), поэтому строка не активируется: ни мышь по
//!   рельсу, ни вторичный клик по значку выбору строки не срабатывают.
//! - Маска рисуется `canvas`-путями по тем же координатам, что
//!   `paint_mask` в egui (полотно-эллипс, боковые острия, вырезы глаз и
//!   выемка сверху); цвет вырезов — подложка строки в покое, под курсором
//!   второй слой с подложкой hover (как hover-слой значка у кнопок набора).
//! - Растровый значок приходит готовым изображением GPUI
//!   ([`RasterIcon`]): декодированные байты (PNG/ICO/favicon/exe) или
//!   [`RenderImage`](gpui::RenderImage) из RGBA; слот фиксированного размера
//!   держит пропорции (`ObjectFit::Contain` у `img` GPUI), без картинки в
//!   слоте — инициал имени semibold.
//!
//! Подключение (делает интегратор): в `lib.rs` — `pub mod rows_ext;`, методы
//! строки ставятся цепочкой на обычном [`ListRow`](crate::rows::ListRow):
//!
//! ```text
//! ListRow::at(palette, id, name)
//!     .label(name)
//!     .density(RowDensity::COMPACT)
//!     .variant(RowVariant::Card)
//!     .icon(RasterIcon::from_rgba(w, h, &rgba).expect("RGBA значка"))
//!     .detail("Запущен", Tone::Success)
//!     .digit(2, "Клавиша 2 — Aurora")
//!     .mask(MaskSpec::new(MaskKind::Active, "Открыть приватно в Aurora"))
//!     .expand(false, "Профили Aurora")
//!     .on_mask_click(cx, move |this, window, cx| this.open_private(i, cx))
//!     .on_expand_click(cx, move |this, window, cx| this.toggle(i, cx))
//!     .on_icon_secondary_click(cx, move |this, window, cx| this.folder(i, cx))
//! ```
//!
//! Имя строки для диктора составляет вызывающий (правило набора: имя не
//! выводится из подписи), но цифра и состояния в него обязаны попадать —
//! для этого есть [`row_accessible_name`].

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, Background, Bounds, Hsla, ImageFormat, PathBuilder, Pixels, RenderImage, Rgba, canvas, img, point, px,
};

use crate::icons::Icon;
use crate::palette::Palette;
use crate::types::Tone;

/// Резерв справа строки под полосу прокрутки списка, px (вне рельса,
/// `SCROLLBAR_RESERVE` в программе выбора): правый край шеврона не доходит до кромки.
/// пустым его не делают даже плотные строки — x рельса одинаков везде.
pub const RAIL_RIGHT_RESERVE: f32 = 14.0;
/// Ширина слота шеврона, px (`CHEV_ZONE_W` = `RailGeometry.expand_w`).
pub const RAIL_EXPAND_W: f32 = 28.0;
/// Ширина кнопки действия (маски), px (`MASK_ZONE_W` = `action_w`).
pub const RAIL_ACTION_W: f32 = 32.0;
/// Ширина колонки цифры, px (`DIGIT_ZONE_W` = `digit_w`).
pub const RAIL_DIGIT_W: f32 = 20.0;
/// Зазор между зонами рельса, px (`RAIL_GAP` = `gap`).
pub const RAIL_GAP: f32 = 4.0;
/// Зазор от текста строки до колонки цифры, px (`text_gap`).
pub const RAIL_TEXT_GAP: f32 = 8.0;
/// Глиф маски в её кнопке, px (в egui-вызове программы выбора — 19).
pub const MASK_GLYPH: f32 = 19.0;
/// Глиф шеврона, px (как `icon_button_rect` рельса в egui: 16).
pub const CHEVRON_GLYPH: f32 = 16.0;
/// Отступ слота значка от левого края строки, px (`rect.left() + 12.0`).
pub const ICON_PAD_X: f32 = 12.0;
/// Зазор между слотом значка и текстом, px (`+ 8.0` после слота).
pub const ICON_TEXT_GAP: f32 = 8.0;
/// Точка статуса второй строки: радиус, px (`circle_filled(…, 2.5, …)`).
pub const DETAIL_DOT_R: f32 = 2.5;
/// Высота второй строки, px (метрика `second_h` в `two_line_text`).
pub const DETAIL_H: f32 = 16.0;
/// Зазор между именем и второй строкой, px (`2.0` там же).
pub const DETAIL_GAP: f32 = 2.0;
/// Ширина моноширинного хвоста второй строки не больше этой, px.
pub const DETAIL_MONO_MAX_W: f32 = 150.0;
/// Зазор между статусами и монохвостом, px.
pub const DETAIL_MONO_GAP: f32 = 12.0;
/// Смещение центра полоски выбранного от левого края групповой строки и
/// карточки, px (`stripe_center_offset = 4.0` в программе выбора; у обычной
/// строки полоска у самой кромки — центр 1.5).
pub const STRIPE_OFFSET_INSET: f32 = 4.0;
/// Центр полоски выбранного у обычной строки (без расширения), px.
pub const STRIPE_OFFSET_EDGE: f32 = 1.5;
/// Inset заливки групповой строки, px (`row_spec.inset = 1.0`).
pub const GROUPED_INSET: f32 = 1.0;

/// Полная ширина правого рельса от правого края строки: резерв 14 + шеврон 28
/// + зазор 4 + маска 32 + зазор 4 + цифра 20 + зазор до текста 8 = 110
///   (`RIGHT_ZONES_W` в программе выбора). Зоны закреплены: отсутствующий элемент
///   рельса место не сдвигает — x текста и маски одинаковы на всех строках.
pub const fn rail_total_w() -> f32 {
    RAIL_RIGHT_RESERVE + RAIL_EXPAND_W + RAIL_GAP + RAIL_ACTION_W + RAIL_GAP + RAIL_DIGIT_W + RAIL_TEXT_GAP
}

/// Смещение правого края текстовой зоны от правого края строки, px: то же,
/// что [`rail_total_w`], но назван по смыслу вызывающего (`text_right` в
/// egui-рельсе) — текст заканчивается за `RAIL_TEXT_GAP` до цифры.
pub const fn rail_text_right_inset() -> f32 {
    rail_total_w()
}

/// Геометрия рельса по ширине строки: x левых краёв каждой зоны от левого
/// края строки и правый край текста. Та же арифметика, что
/// `rail_rects(row_rect, geometry)` в egui-`rows_ext`, только в относительных
/// координатах (в GPUI раскладку делает flex, числа здесь — её сверка).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RailOffsets {
    /// Левый край колонки цифры.
    pub digit_x: f32,
    /// Левый край кнопки маски.
    pub action_x: f32,
    /// Левый край слота шеврона.
    pub expand_x: f32,
    /// Правый край текста строки.
    pub text_right: f32,
}

/// Рассчитать [`RailOffsets`] по полной ширине строки `row_w`.
pub fn rail_offsets(row_w: f32) -> RailOffsets {
    let right = row_w - RAIL_RIGHT_RESERVE;
    let expand_x = right - RAIL_EXPAND_W;
    let action_x = expand_x - RAIL_GAP - RAIL_ACTION_W;
    let digit_x = action_x - RAIL_GAP - RAIL_DIGIT_W;
    RailOffsets { digit_x, action_x, expand_x, text_right: digit_x - RAIL_TEXT_GAP }
}

/// Плотность строк окна выбора (`RowDensity` в программе выбора): высоты строк,
/// слот и бокс значка, размер имени. Числа — утверждённая сетка 12.12
/// программы; набор их не навязывает (обычная строка это [`crate::sizes`]),
/// а несёт как готовый пресет для строк с рельсом.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowDensity {
    /// Высота строки браузера.
    pub browser_h: f32,
    /// Высота подстроки (профиль/контейнер).
    pub subrow_h: f32,
    /// Слот значка (фиксированный квадрат, плитка).
    pub icon_slot: f32,
    /// Бокс картинки внутри слота (пропорции сохраняются).
    pub icon_box: f32,
    /// Размер имени браузера, px, semibold.
    pub browser_name_size: f32,
    /// Размер имени подстроки, px, semibold.
    pub profile_name_size: f32,
}

impl RowDensity {
    /// Компактно: браузер 52, подстрока 44, слот 28, бокс 24, имена 14/14.
    pub const COMPACT: RowDensity = RowDensity {
        browser_h: 52.0,
        subrow_h: 44.0,
        icon_slot: 28.0,
        icon_box: 24.0,
        browser_name_size: 14.0,
        profile_name_size: 14.0,
    };
    /// Крупно: браузер 80, подстрока 56, слот 44, бокс 38, имена 18/16.
    pub const LARGE: RowDensity = RowDensity {
        browser_h: 80.0,
        subrow_h: 56.0,
        icon_slot: 44.0,
        icon_box: 38.0,
        browser_name_size: 18.0,
        profile_name_size: 16.0,
    };
}

/// Растровый значок строки: готовое изображение GPUI в любом источнике,
/// который `img` GPUI умеет показать в фиксированном слоте.
///
/// - [`RasterIcon::from_render_image`] — уже декодированная картинка
///   (например, результат `use_render_image` у `gpui::Image`);
/// - [`RasterIcon::from_encoded`] — байты формата (PNG/ICO/…) — путь
///   favicon и значков exe;
/// - [`RasterIcon::from_rgba`] — сырые RGBA-пиксели (аватар, свежеснятую
///   иконку): проверка длины буфера здесь, преобразование в BGRA, которую
///   ждёт `RenderImage`, — тоже.
#[derive(Clone)]
pub enum RasterIcon {
    /// Декодированное GPUI-изображение.
    Render(Arc<RenderImage>),
    /// Кодированные байты с форматом (декодирует сама платформа при рендере).
    Encoded(Arc<gpui::Image>),
}

impl RasterIcon {
    /// Готовое GPUI-изображение (декодировано вызывающим).
    pub fn from_render_image(image: Arc<RenderImage>) -> RasterIcon {
        RasterIcon::Render(image)
    }

    /// Кодированные байты (PNG, ICO, JPEG…): формат и байты — вызывающему,
    /// декодирование — платформе GPUI при первом рендере.
    pub fn from_encoded(format: ImageFormat, bytes: Vec<u8>) -> RasterIcon {
        RasterIcon::Encoded(Arc::new(gpui::Image::from_bytes(format, bytes)))
    }

    /// Сырые RGBA-пиксели `width × height` (порядок R, G, B, A по байтам):
    /// `None`, если длина не сходится с размерами. Каналы R и B меняются
    /// местами: `RenderImage` хранит BGRA (так декодирует его платформа).
    pub fn from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<RasterIcon> {
        if width == 0 || height == 0 {
            return None;
        }
        let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
        if rgba.len() != expected {
            return None;
        }
        let mut bgra = rgba.to_vec();
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let buffer = image::RgbaImage::from_raw(width, height, bgra)?;
        let frame = image::Frame::new(buffer);
        Some(RasterIcon::Render(Arc::new(RenderImage::new(vec![frame]))))
    }

    /// Элемент `img` GPUI из источника (размер и `ObjectFit` ставит строка).
    pub(crate) fn element(self) -> gpui::Img {
        match self {
            RasterIcon::Render(image) => img(image),
            RasterIcon::Encoded(image) => img(image),
        }
    }
}

/// Вариант поверхности строки (`ListRowSpec` в egui-`rows_ext`):
///
/// - `Plain` — обычная строка набора: прозрачная (под курсором `hover`),
///   выбранная — `raised` с полоской у кромки, радиус 6;
/// - `Grouped` — строка на общей групповой поверхности списка: заливка на
///   1 px уже строки (inset), радиус 6, полоска выбранного с центром в 4 px
///   от левого края; своей рамки нет;
/// - `Card` — отдельная карточка: всегда залита (`card`, выбранная —
///   `raised`), радиус карточки 10, кромка `surface_border` (у выбранной —
///   `border_strong`), полоска с центром в 4 px.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowVariant {
    /// Обычная строка набора (поведение по умолчанию).
    #[default]
    Plain,
    /// Групповая строка: inset 1, без своей заливки и кромки в покое.
    Grouped,
    /// Отдельная карточка: заливка и кромка всегда.
    Card,
}

/// Разрешённая поверхность строки: заливка в покое, кромка, радиус и inset —
/// то, что вызывающий egui задавал полями `ListRowSpec` вручную
/// (`inset`, `corner`, `always_fill`, `stroke`, `stripe_center_offset`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceSpec {
    /// Заливка в покое; `None` — прозрачная (под курсором — `hover`).
    pub fill: Option<Rgba>,
    /// Кромка карточки; `None` — кромки нет (рамку фокуса рисует строка).
    pub stroke: Option<Rgba>,
    /// Сколько px заливка уже прямоугольника строки с каждой стороны.
    pub inset: f32,
    /// Радиус заливки и кромки, px.
    pub corner: f32,
    /// Центр полоски выбранного от левого края строки, px.
    pub stripe_offset: f32,
}

/// Кромка спокойной поверхности: середина между `border` и `border_strong`
/// в гамме (`lerp_to_gamma(…, 0.5)` в egui-наборе). Делегат в
/// [`crate::surfaces::surface_border`] — единственная реализация в наборе,
/// побайтовая середина здесь раньше расходилась с паритетной гамма-версией.
pub fn surface_border(palette: &Palette) -> Rgba {
    crate::surfaces::surface_border(palette)
}

/// Плитка слота значка: тон спокойной поверхности, но в HC-палитре
/// (`border == text`) сплошная плитка съела бы инициал — там остаётся `raised`
/// (`tile_fill` в программе выбора).
pub fn tile_fill(palette: &Palette) -> Rgba {
    if palette.border == palette.text { palette.raised } else { surface_border(palette) }
}

/// Поверхность строки по варианту, палитре и состоянию. Под курсором — как у
/// обычной строки набора: выбранная не меняется, обычная берёт `hover`
/// (применяет рендер строки, здесь только покой).
pub fn surface_spec(variant: RowVariant, palette: &Palette, selected: bool, enabled: bool) -> SurfaceSpec {
    let edge = surface_border(palette);
    match variant {
        RowVariant::Plain => SurfaceSpec {
            fill: if selected { Some(palette.raised) } else { None },
            stroke: None,
            inset: 0.0,
            corner: crate::sizes::RADIUS_CONTROL,
            stripe_offset: STRIPE_OFFSET_EDGE,
        },
        RowVariant::Grouped => SurfaceSpec {
            fill: if selected { Some(palette.raised) } else { None },
            stroke: None,
            inset: GROUPED_INSET,
            corner: crate::sizes::RADIUS_CONTROL,
            stripe_offset: STRIPE_OFFSET_INSET,
        },
        RowVariant::Card => SurfaceSpec {
            fill: Some(if selected { palette.raised } else { palette.card }),
            stroke: Some(if selected && enabled { palette.border_strong } else { edge }),
            inset: 0.0,
            corner: crate::sizes::RADIUS_CARD,
            stripe_offset: STRIPE_OFFSET_INSET,
        },
    }
}

/// Состояние маски приватного запуска в рельсе (`MaskKind` в egui-обёртке
/// программы выбора): рабочей кнопкой, приглушённой (действие не обещают, но
/// объясняют подсказкой — клик проходит в гейт программы), или выключенной.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaskKind {
    /// Рабочая маска: глиф `weak`, под курсором — `text`, курсор-рука.
    Active,
    /// Приглушённая: глиф тише (`faint`, под курсором `weak`), курсор обычный,
    /// но клик обрабатывается — подсказка и имя несут ограничение.
    Dimmed,
    /// Выключенная: глиф `faint`, клика нет, в дереве — отключённый узел.
    Disabled,
}

/// Маска рельса: состояние, доступное имя и подсказка — обязательны оба текста
/// (подсказка по умолчанию совпадает с именем, как у egui-рельса).
#[derive(Debug, Clone, PartialEq)]
pub struct MaskSpec {
    /// Состояние маски.
    pub kind: MaskKind,
    /// Имя для диктора («Открыть приватно в Aurora»).
    pub label: gpui::SharedString,
    /// Подсказка при наведении (у рабочей обычно имя + сочетание).
    pub tip: gpui::SharedString,
}

impl MaskSpec {
    /// Маска с именем для диктора; подсказка — то же имя.
    pub fn new(kind: MaskKind, label: impl Into<gpui::SharedString>) -> MaskSpec {
        let label: gpui::SharedString = label.into();
        MaskSpec { kind, label: label.clone(), tip: label }
    }

    /// Подсказка при наведении; имя для диктора не меняется.
    pub fn tooltip(mut self, tip: impl Into<gpui::SharedString>) -> MaskSpec {
        self.tip = tip.into();
        self
    }

    /// Сработает ли маска сейчас: рабочая и приглушённая кликабельны,
    /// выключенная — нет (`enabled` строки проверяет вызывающий рендер).
    pub fn clickable(&self) -> bool {
        self.kind != MaskKind::Disabled
    }
}

/// Метка-цифра рельса: на экране только цифра (моноширинная, `weak`), полное
/// имя («Клавиша 2 — Aurora») — подсказка и часть имени строки для диктора
/// (см. [`row_accessible_name`]). Значение — 1–9: десятой клавиши ряда нет.
#[derive(Debug, Clone, PartialEq)]
pub struct DigitMark {
    /// Цифра 1–9.
    pub value: usize,
    /// Готовая доступная подпись целиком.
    pub label: gpui::SharedString,
}

impl DigitMark {
    /// Цифра с готовой подписью; вне 1–9 — ошибка отладочной сборки.
    pub fn new(value: usize, label: impl Into<gpui::SharedString>) -> DigitMark {
        debug_assert!((1..=9).contains(&value), "цифра рельса — 1–9, дано {value}");
        DigitMark { value, label: label.into() }
    }
}

/// Кнопка раскрытия рельса: состояние и готовая подпись для диктора
/// (`ExpandMark` в egui): глиф — `ChevronUp` у раскрытой, `ArrowDown` у
/// закрытой, состояние раскрытия в дереве — `expanded` (у зоны с обработчиком).
#[derive(Debug, Clone, PartialEq)]
pub struct ExpandMark {
    /// Раскрыта ли группа.
    pub expanded: bool,
    /// Имя для диктора и подсказка.
    pub label: gpui::SharedString,
}

impl ExpandMark {
    /// Раскрытие в состоянии `expanded` с подписью.
    pub fn new(expanded: bool, label: impl Into<gpui::SharedString>) -> ExpandMark {
        ExpandMark { expanded, label: label.into() }
    }
}

/// Икона шеврона по состоянию раскрытия (та же пара, что в egui-рельсе).
pub fn chevron_icon(expanded: bool) -> Icon {
    if expanded { Icon::ChevronUp } else { Icon::ArrowDown }
}

/// Имя строки для диктора с цифрой и состояниями: правило набора — имя
/// составляет вызывающий и не выводится из подписи, но у расширенной строки
/// цифра и вторая строка в имя обязаны попадать (иначе диктор их не узнает:
/// цифра на экране — просто цифра, статусы — цветные подписи).
/// Собирает `имя, клавиша N, состояние1, состояние2` из непустых частей;
/// пустые части пропускаются, разделитель — запятая с пробелом.
pub fn row_accessible_name(name: &str, digit: Option<usize>, states: &[&str]) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !name.is_empty() {
        parts.push(name.to_string());
    }
    if let Some(n) = digit {
        parts.push(n.to_string());
    }
    for state in states {
        if !state.is_empty() {
            parts.push((*state).to_string());
        }
    }
    parts.join(", ")
}

/// Точка (x, y) в относительных координатах 0..1 — геометрия маски до масштаба.
pub type UnitPoint = (f32, f32);

/// Многоугольники маски в единичном квадрате — та же формула, что
/// `paint_mask` в egui (`rows_ext.rs`): центр (0.5, 0.5), ширина `w = 1`
/// (масштабирует вызывающий), высота `h = 0.58`. Возвращает силуэт (острия и
/// полотно) и вырезы (верхняя выемка и два глаза), которые красятся подложкой.
/// Эллипсы разложены 48-угольниками, как круги значков набора.
pub fn mask_unit_shapes() -> (Vec<Vec<UnitPoint>>, Vec<Vec<UnitPoint>>) {
    let (cx, cy) = (0.5f32, 0.5f32);
    let w = 1.0f32;
    let h = w * 0.58;
    let mut silhouette: Vec<Vec<UnitPoint>> = Vec::new();
    for side in [-1.0f32, 1.0] {
        let tip = cx + side * w * 0.50;
        let base = cx + side * w * 0.38;
        silhouette.push(vec![(base, cy - h * 0.18), (tip, cy - h * 0.05), (base, cy + h * 0.30)]);
    }
    silhouette.push(ellipse_unit(cx, cy, w * 0.44, h * 0.5));
    let mut cutouts: Vec<Vec<UnitPoint>> = Vec::new();
    cutouts.push(ellipse_unit(cx, cy - h * 0.48, w * 0.10, h * 0.12));
    for side in [-1.0f32, 1.0] {
        cutouts.push(ellipse_unit(cx + side * w * 0.18, cy, w * 0.10, h * 0.16));
    }
    (silhouette, cutouts)
}

/// Эллипс в единичных координатах 48-угольником.
fn ellipse_unit(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<UnitPoint> {
    (0..48)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 48.0;
            (cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// Пути GPUI для единичных многоугольников маски в квадрате `bounds`
/// (вписан по меньшей стороне и отцентрован, как значки набора).
fn mask_paths(bounds: Bounds<Pixels>, polygons: &[Vec<UnitPoint>]) -> Vec<gpui::Path> {
    let side = bounds.size.width.min(bounds.size.height);
    let scale = f32::from(side);
    let origin = bounds.center() - point(px(scale / 2.0), px(scale / 2.0));
    let at = |p: UnitPoint| origin + point(px(p.0 * scale), px(p.1 * scale));
    polygons
        .iter()
        .map(|polygon| {
            let mut builder = PathBuilder::fill();
            for (i, &p) in polygon.iter().enumerate() {
                if i == 0 {
                    builder.move_to(at(p));
                } else {
                    builder.line_to(at(p));
                }
            }
            builder.close();
            builder.build().unwrap_or_else(|e| panic!("маска приватного запуска: путь не собрался: {e}"))
        })
        .collect()
}

/// Элемент маски заданного размера: силуэт цветом `fg`, вырезы — цветом
/// `cutout` (подложка под маской в этот момент: покой или hover — решает
/// вызывающий/строка). Размер — сторона квадрата глифа (19 в рельсе).
pub fn mask_element(size: Pixels, fg: Hsla, cutout: Hsla) -> AnyElement {
    canvas(
        move |_, _, _| (),
        move |bounds, _, window, _| {
            let (silhouette, cutouts) = mask_unit_shapes();
            let fg_bg: Background = fg.into();
            for path in mask_paths(bounds, &silhouette) {
                window.paint_path(path, fg_bg);
            }
            let cut_bg: Background = cutout.into();
            for path in mask_paths(bounds, &cutouts) {
                window.paint_path(path, cut_bg);
            }
        },
    )
    .size(size)
    .into_any_element()
}

/// Цвета маски по состоянию и наведению (`icon_button_rect` в egui: рабочая —
/// `weak`, под курсором/в фокусе — `text`; приглушённая — `faint`, под
/// курсором `weak`; выключенная — всегда `faint`). Возвращает пару
/// (покой, под курсором).
pub fn mask_colors(palette: &Palette, kind: MaskKind, row_enabled: bool) -> (Rgba, Rgba) {
    if !row_enabled || kind == MaskKind::Disabled {
        return (palette.faint, palette.faint);
    }
    match kind {
        MaskKind::Active => (palette.weak, palette.text),
        MaskKind::Dimmed => (palette.faint, palette.weak),
        MaskKind::Disabled => (palette.faint, palette.faint),
    }
}

/// Тон второй строки по палитре (цвет — не единственный носитель смысла:
/// рядом всегда текст статуса). Отключённая строка красит всё в `faint`.
pub fn detail_color(palette: &Palette, tone: Tone, row_enabled: bool) -> Rgba {
    if !row_enabled {
        return palette.faint;
    }
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    fn palette(dark: bool) -> Palette {
        Palette::new(dark, Accent::default())
    }

    #[test]
    fn rail_geometry_matches_rows_ext() {
        // `rail_rects` в egui-rows_ext (rev 2786f82) и сетка окна выбора 12.12:
        // резерв 14, шеврон 28, маска 32, цифра 20, зазоры 4 и 8 до текста.
        assert_eq!(RAIL_RIGHT_RESERVE, 14.0);
        assert_eq!(RAIL_EXPAND_W, 28.0);
        assert_eq!(RAIL_ACTION_W, 32.0);
        assert_eq!(RAIL_DIGIT_W, 20.0);
        assert_eq!(RAIL_GAP, 4.0);
        assert_eq!(RAIL_TEXT_GAP, 8.0);
        assert_eq!(MASK_GLYPH, 19.0);
        assert_eq!(CHEVRON_GLYPH, 16.0);
        assert_eq!(rail_total_w(), 110.0, "RIGHT_ZONES_W окна выбора: 14+28+4+32+4+20+8");
        assert_eq!(rail_text_right_inset(), rail_total_w());

        let row_w = 426.0; // строка в egui-тесте: left 10, ширина 416
        let o = rail_offsets(row_w);
        let right = row_w - RAIL_RIGHT_RESERVE;
        assert!((o.expand_x + RAIL_EXPAND_W - right).abs() < 0.01, "резерв справа: {o:?}");
        assert!((o.expand_x - o.action_x - RAIL_ACTION_W - RAIL_GAP).abs() < 0.01, "зазор маска/шеврон");
        assert!((o.action_x - o.digit_x - RAIL_DIGIT_W - RAIL_GAP).abs() < 0.01, "зазор цифра/маска");
        assert!((o.digit_x - o.text_right - RAIL_TEXT_GAP).abs() < 0.01, "зазор текст/цифра");
        assert_eq!(o.text_right, row_w - 110.0);
    }

    #[test]
    fn densities_match_picker_grid() {
        // `RowDensity` компактно/крупно в picker.rs программы выбора.
        let c = RowDensity::COMPACT;
        assert_eq!((c.browser_h, c.subrow_h, c.icon_slot, c.icon_box), (52.0, 44.0, 28.0, 24.0));
        assert_eq!((c.browser_name_size, c.profile_name_size), (14.0, 14.0));
        let l = RowDensity::LARGE;
        assert_eq!((l.browser_h, l.subrow_h, l.icon_slot, l.icon_box), (80.0, 56.0, 44.0, 38.0));
        assert_eq!((l.browser_name_size, l.profile_name_size), (18.0, 16.0));
    }

    #[test]
    fn raster_from_rgba_validates_and_swaps_to_bgra() {
        // Красный пиксель RGBA(255, 0, 0, 255) в RenderImage лежит как BGRA.
        let img = RasterIcon::from_rgba(1, 1, &[255, 0, 0, 255]).expect("1x1 RGBA");
        let RasterIcon::Render(image) = &img else { panic!("RGBA собирается в Render") };
        assert_eq!(image.as_bytes(0), Some(&[0u8, 0, 255, 255][..]));
        assert_eq!(image.size(0).width.0, 1);
        assert_eq!(image.size(0).height.0, 1);

        // Чужая длина и нули — отказ, не молчаливая картинка.
        assert!(RasterIcon::from_rgba(2, 2, &[0u8; 15]).is_none());
        assert!(RasterIcon::from_rgba(2, 2, &[0u8; 17]).is_none());
        assert!(RasterIcon::from_rgba(0, 2, &[]).is_none());
        assert!(RasterIcon::from_rgba(2, 0, &[]).is_none());
        assert!(RasterIcon::from_rgba(u32::MAX, u32::MAX, &[]).is_none(), "переполнение длины");
    }

    #[test]
    fn surface_specs_match_list_row_spec() {
        for dark in [true, false] {
            let p = palette(dark);
            let plain = surface_spec(RowVariant::Plain, &p, false, true);
            assert_eq!(plain.fill, None, "обычная прозрачная");
            assert_eq!(plain.stroke, None);
            assert_eq!(plain.inset, 0.0);
            assert_eq!(plain.corner, crate::sizes::RADIUS_CONTROL);
            assert_eq!(plain.stripe_offset, STRIPE_OFFSET_EDGE);
            assert_eq!(surface_spec(RowVariant::Plain, &p, true, true).fill, Some(p.raised));

            // Grouped: inset 1 (`row_spec.inset = 1.0`), радиус контрола,
            // полоска с центром в 4 (`stripe_center_offset`), без заливки.
            let grouped = surface_spec(RowVariant::Grouped, &p, false, true);
            assert_eq!(grouped.fill, None);
            assert_eq!(grouped.inset, GROUPED_INSET);
            assert_eq!(GROUPED_INSET, 1.0);
            assert_eq!(grouped.corner, crate::sizes::RADIUS_CONTROL);
            assert_eq!(grouped.stripe_offset, STRIPE_OFFSET_INSET);
            assert_eq!(STRIPE_OFFSET_INSET, 4.0);
            assert_eq!(surface_spec(RowVariant::Grouped, &p, true, true).fill, Some(p.raised));

            // Card: всегда залита, радиус карточки, кромка спокойная,
            // у выбранной — border_strong и raised.
            let card = surface_spec(RowVariant::Card, &p, false, true);
            assert_eq!(card.fill, Some(p.card));
            assert_eq!(card.corner, crate::sizes::RADIUS_CARD);
            assert_eq!(card.stroke, Some(surface_border(&p)));
            let card_sel = surface_spec(RowVariant::Card, &p, true, true);
            assert_eq!(card_sel.fill, Some(p.raised));
            assert_eq!(card_sel.stroke, Some(p.border_strong));
        }
    }

    #[test]
    fn surface_border_is_midpoint_between_borders() {
        for dark in [true, false] {
            let p = palette(dark);
            let mid = surface_border(&p);
            // Делегат в гамма-версию surfaces (паритет с egui lerp_to_gamma),
            // а не побайтовая середина; значение — строго между краями.
            assert_eq!(mid, crate::surfaces::surface_border(&p));
            for (m, a, b) in [
                (mid.r, p.border.r, p.border_strong.r),
                (mid.g, p.border.g, p.border_strong.g),
                (mid.b, p.border.b, p.border_strong.b),
            ] {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                assert!(m >= lo && m <= hi, "{m} not between {lo} and {hi}");
            }
        }
    }

    #[test]
    fn mask_kinds_clickability_and_colors() {
        assert!(MaskSpec::new(MaskKind::Active, "Открыть").clickable());
        assert!(MaskSpec::new(MaskKind::Dimmed, "Недоступно приватно").clickable(), "приглушённая кликабельна");
        assert!(!MaskSpec::new(MaskKind::Disabled, "Выключено").clickable());

        let spec = MaskSpec::new(MaskKind::Dimmed, "Ограничение").tooltip("Комбинация не поддерживается");
        assert_eq!(&*spec.label, "Ограничение", "имя не меняется от подсказки");
        assert_eq!(&*spec.tip, "Комбинация не поддерживается");

        for dark in [true, false] {
            let p = palette(dark);
            assert_eq!(mask_colors(&p, MaskKind::Active, true), (p.weak, p.text));
            assert_eq!(mask_colors(&p, MaskKind::Dimmed, true), (p.faint, p.weak));
            assert_eq!(mask_colors(&p, MaskKind::Disabled, true), (p.faint, p.faint));
            assert_eq!(mask_colors(&p, MaskKind::Active, false), (p.faint, p.faint), "строка выключена — всё faint");
        }
    }

    #[test]
    fn mask_shapes_match_paint_mask_formula() {
        let (silhouette, cutouts) = mask_unit_shapes();
        // Два боковых острия-треугольника и полотно-эллипс.
        assert_eq!(silhouette.len(), 3);
        assert_eq!(silhouette[0].len(), 3);
        assert_eq!(silhouette[1].len(), 3);
        assert_eq!(silhouette[2].len(), 48, "полотно — эллипс 48-угольником");
        // Вырезы: верхняя выемка и два глаза.
        assert_eq!(cutouts.len(), 3);
        for cut in &cutouts {
            assert_eq!(cut.len(), 48);
        }
        // Все точки — внутри единичного квадрата (с допуском на острие ровно 1.0/0.0).
        for poly in silhouette.iter().chain(cutouts.iter()) {
            for &(x, y) in poly {
                assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y), "точка вне квадрата: ({x}, {y})");
            }
        }
        // Симметрия силуэта: острия зеркальны относительно x=0.5, глаза — тоже.
        let mirror = |poly: &[UnitPoint]| -> Vec<UnitPoint> {
            let mut v: Vec<UnitPoint> = poly.iter().map(|&(x, y)| (1.0 - x, y)).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            v
        };
        let sorted = |poly: &[UnitPoint]| {
            let mut v = poly.to_vec();
            v.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            v
        };
        let mirrored_eq = |a: &[UnitPoint], b: &[UnitPoint]| {
            a.len() == b.len() && a.iter().zip(b).all(|(p, q)| (p.0 - q.0).abs() < 1e-5 && (p.1 - q.1).abs() < 1e-5)
        };
        assert!(mirrored_eq(&mirror(&silhouette[0]), &sorted(&silhouette[1])), "острия зеркальны");
        // Глаза: множества точек с допуском (сортировка при почти равных x
        // может поменять соседей местами — попарное сравнение было бы ложным).
        let near =
            |set: &[UnitPoint], p: UnitPoint| set.iter().any(|q| (p.0 - q.0).abs() < 1e-5 && (p.1 - q.1).abs() < 1e-5);
        let eye_l: Vec<UnitPoint> = cutouts[1].iter().map(|&(x, y)| (1.0 - x, y)).collect();
        assert!(
            eye_l.iter().all(|p| near(&cutouts[2], *p)) && cutouts[2].iter().all(|p| near(&eye_l, *p)),
            "глаза зеркальны"
        );
        // Полотно: полуоси 0.44 и 0.58/2=0.29 от центра.
        let body = &silhouette[2];
        let xs: Vec<f32> = body.iter().map(|p| p.0).collect();
        let ys: Vec<f32> = body.iter().map(|p| p.1).collect();
        assert!((xs.iter().copied().min_by(f32::total_cmp).unwrap() - 0.06).abs() < 0.01);
        assert!((xs.iter().copied().max_by(f32::total_cmp).unwrap() - 0.94).abs() < 0.01);
        assert!((ys.iter().copied().min_by(f32::total_cmp).unwrap() - 0.21).abs() < 0.01);
        assert!((ys.iter().copied().max_by(f32::total_cmp).unwrap() - 0.79).abs() < 0.01);
    }

    #[test]
    fn accessible_name_includes_digit_and_states() {
        assert_eq!(row_accessible_name("Aurora", Some(2), &["Запущен", "3 профиля"]), "Aurora, 2, Запущен, 3 профиля");
        assert_eq!(row_accessible_name("Aurora", None, &["Запущен"]), "Aurora, Запущен");
        assert_eq!(row_accessible_name("Aurora", Some(1), &[]), "Aurora, 1");
        assert_eq!(row_accessible_name("Aurora", None, &[]), "Aurora");
        // Пустые части не оставляют висячих разделителей.
        assert_eq!(row_accessible_name("Aurora", None, &["", "работает"]), "Aurora, работает");
        assert_eq!(row_accessible_name("", Some(3), &[]), "3");
    }

    #[test]
    fn marks_keep_their_labels() {
        let digit = DigitMark::new(2, "Клавиша 2 — Aurora");
        assert_eq!(digit.value, 2);
        assert_eq!(&*digit.label, "Клавиша 2 — Aurora");
        let expand = ExpandMark::new(true, "Профили Aurora");
        assert!(expand.expanded);
        assert_eq!(chevron_icon(true), Icon::ChevronUp);
        assert_eq!(chevron_icon(false), Icon::ArrowDown);
    }

    #[test]
    fn detail_colors_follow_tones_and_disable() {
        for dark in [true, false] {
            let p = palette(dark);
            assert_eq!(detail_color(&p, Tone::Neutral, true), p.weak);
            assert_eq!(detail_color(&p, Tone::Accent, true), p.accent_text);
            assert_eq!(detail_color(&p, Tone::Success, true), p.success);
            assert_eq!(detail_color(&p, Tone::Warning, true), p.warning);
            assert_eq!(detail_color(&p, Tone::Danger, true), p.danger);
            assert_eq!(detail_color(&p, Tone::Success, false), p.faint);
        }
    }
}
