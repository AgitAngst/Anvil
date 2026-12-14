//! Строка списка набора: подпись и вторичный текст, выбранное и недоступное
//! состояния, фокус, доступность и длинные строки.
//!
//! Числа и цвета — те же, что у `list_row` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`) и в `docs/STYLE.md` §9a и §3–§4:
//! высота 44 ([`sizes::LIST_ROW_H`], у строки профиля или шага — 52 через
//! `.height(...)`), радиус 6 ([`sizes::RADIUS_CONTROL`]), выбранная —
//! подложка `raised` и полоска акцента 3 × 28 слева, под курсором — `hover`.
//! Подпись — основной текст 14 ([`BODY`]; у выбранной строки — полужирным,
//! полужирный у выбранного пункта разрешён шкалой), вторичный текст —
//! пояснение 13 `weak` ([`NOTE`]). Цветного текста на `raised` и `hover` нет:
//! состояние несут полоска, подложка и полужирность, а не цвет букв.
//!
//! Отличие от egui-образца — осознанное и по `docs/GPUI-KIT.md` §3 и §6:
//! там `list_row` рисует только фон, не берёт фокус и отдаёт клик вызывающему,
//! а здесь строка — полноценный элемент: со своей ролью, именем, остановкой
//! Tab и видимым фокусом (рамка 2 px `accent_text`, как у кнопок набора).
//! Enter/Space на сфокусированной строке, клик мыши и активация из дерева
//! доступности идут одним каналом [`ListRow::on_click`] ровно по разу на
//! нажатие: GPUI 0.3 сам синтезирует клик клавиатуры на отпускании клавиши,
//! своего обработчика клавиш у строки нет (иначе двойное срабатывание —
//! проверено живым стендом кнопок). Стрелки ↑/↓ по списку ходят у вызывающего
//! (перенос фокуса на соседнюю строку или `focus_next`/`focus_prev` цикла Tab):
//! строка не знает соседей и клавишных обработчиков не ставит. Исключение —
//! блок [`NavRows`]: он знает все строки, поэтому ↑/↓ и Home/End двигают фокус
//! внутри блока сами (по кругу, пропуская отключённые), а активацию по-прежнему
//! даёт только Enter/Space, клик или Invoke.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): конструкторы принимают
//! `id` и имя для диктора обязательными аргументами и сами ставят роль
//! [`Role::ListItem`], имя и `aria_selected`.
//! Имя из подписи автоматически не выводится: вызывающий составляет его сам —
//! при вторичном тексте обычно `format!("{label}, {secondary}")`, как собирали
//! подписи строк Пульта в egui-вызовах. Роль именно `ListItem`, а не кнопки,
//! осознанно: на Windows UIA состояние «выбрано» у `ListItem` идёт паттерном
//! SelectionItem (`IsSelected`), а `Select` при этом зовёт тот же Click; у
//! роли кнопки с выставленным `aria_selected` на Windows не осталось бы ни
//! Invoke, ни SelectionItem. Известное ограничение платформы: уже выбранную
//! строку UIA `Select` второй раз не активирует (no-op при том же состоянии) —
//! мышь и Enter/Space её при этом активируют, как раньше.
//!
//! Длинные строки: подпись и вторичный текст не переносятся и не раздвигают
//! строку — обе колонки обрезаются многоточием (`.truncate()` при
//! `min_w(0)`), подпись уступает место первой, полный текст — в имени для
//! диктора и в подсказке при наведении (по умолчанию собирается из подписи и
//! вторичного текста, переопределяется [`.tooltip(...)`](ListRow::tooltip),
//! пустая строка подсказку отключает).
//!
//! Рядом живут пункт боковой навигации [`NavItem`] (`nav_item`: точка тоном,
//! завершающая пилюля, мягкий акцент выбранного, высота 34 — ядро то же, что
//! у строки списка) и блок переходов [`NavRows`] (`nav_rows`: строки по 40 в
//! рамке, роль кнопки, активация индексом). Цвета — только палитра,
//! тексты — RU/EN у вызывающего (набор переводит только словарь [`crate::lang`]).
//!
//! Палитру и ручку фокуса передаёт вызывающий каждый кадр, как у
//! [`Button`](crate::buttons::Button): палитра обязательна в конструкторе
//! (без неё строка не собирается, тёмной подстановки нет), ручка Tab живёт в
//! состоянии вида — набор новую каждый кадр не создаёт. Включённая строка без
//! ручки — ошибка в отладочной сборке (`debug_assert` в `render`).
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod rows;
//! pub use rows::ListRow;
//!
//! // в состоянии вида программы — ручка фокуса на каждую строку (список стабилен):
//! //   строка i:  ElementId::named_usize("project-row", i)
//! // отрисовка (выбранную строку хранит вид, сюда передаёт каждый кадр):
//! for (i, project) in projects.iter().enumerate() {
//!     ListRow::at(palette, ElementId::named_usize("project-row", i), format!("{}, {}", project.name, project.state))
//!         .label(project.name.clone())
//!         .secondary(project.state.clone())
//!         .selected(selected == i)
//!         .focus(focus_handles[index].clone())
//!         .on_click(cx, move |this, _window, cx| this.open(project_id, cx))
//! }
//!
//! // пункт боковой панели (выбранный индекс хранит вид):
//! NavItem::at(palette, ElementId::named_usize("side-project", i), project.name.clone(), project.tone)
//!     .label(project.name.clone())
//!     .trailing(project.badge.clone(), Tone::Accent)
//!     .selected(selected == i)
//!     .focus(focus_handles[i].clone())
//!     .on_click(cx, move |this, _window, cx| this.open_project(i, cx))
//!
//! // блок переходов на страницы (стрелки двигают фокус, Enter/клик — индекс сюда):
//! NavRows::new(palette, "pages", vec![
//!         NavRowOption::new(tr(lang, "Горячие клавиши")).label(tr(lang, "Горячие клавиши")).icon(Icon::Keyboard),
//!         NavRowOption::new(format!("{}, 3", tr(lang, "Профили"))).label(tr(lang, "Профили")).icon(Icon::Layers).value("3"),
//!     ])
//!     .focus_handles(row_handles)
//!     .on_activate(cx, |this, index, _window, _cx| this.open_page(index))
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnyView, App, ClickEvent, Context, ElementId, FocusHandle, KeyDownEvent, MouseButton,
    MouseUpEvent, ObjectFit, Rgba, Role, SharedString, Window, div,
};

use crate::a11y::Semantics;
use crate::icons::Icon;
use crate::palette::Palette;
use crate::rows_ext::{
    CHEVRON_GLYPH, DETAIL_GAP, DETAIL_H, DETAIL_MONO_GAP, DETAIL_MONO_MAX_W, DigitMark, ExpandMark, ICON_PAD_X,
    ICON_TEXT_GAP, MASK_GLYPH, MaskKind, MaskSpec, RAIL_ACTION_W, RAIL_DIGIT_W, RAIL_EXPAND_W, RAIL_GAP,
    RAIL_RIGHT_RESERVE, RAIL_TEXT_GAP, RasterIcon, RowDensity, RowVariant, chevron_icon, detail_color, mask_colors,
    mask_element, surface_spec, tile_fill,
};
use crate::sizes;
use crate::types::Tone;
use crate::typography::{BODY, MONO, NOTE, Role as TextRole};

/// Боковой отступ содержимого строки, px (в `anvil-ui` знак строки стоит
/// через 12 от левого края, текст имени — ещё через знак и отступ).
const PAD_X: f32 = 12.0;
/// Ширина полоски выбранной строки слева, px (`docs/STYLE.md` §9a: 3 × 28).
const BAR_W: f32 = 3.0;
/// Высота полоски выбранной строки, px (`docs/STYLE.md` §9a: 3 × 28).
const BAR_H: f32 = 28.0;
/// Скругление полоски выбранной строки, px (как `rect_filled(bar, 2, …)` в `anvil-ui`).
const BAR_RADIUS: f32 = 2.0;
/// Полоска выбранного пункта навигации короче, чем у строки списка:
/// высота строки минус 16 (`docs/STYLE.md` §9a: бар 3 × (34−16) у `nav_item`).
const NAV_BAR_H: f32 = sizes::NAV_BAR_H - 16.0;
/// Центр точки пункта навигации от левого края, px (`rect.left() + 16` в `anvil-ui`).
const NAV_DOT_CENTER_X: f32 = 16.0;
/// Коробка точки пункта навигации, px: круг радиусом 4 в коробке 10 × 10.
const NAV_DOT_BOX: f32 = 10.0;
/// Радиус точки пункта навигации, px (`circle_filled(…, 4.0, …)` в `anvil-ui`).
const NAV_DOT_RADIUS: f32 = 4.0;
/// Подпись пункта навигации от левого края, px (`rect.left() + 30` в `anvil-ui`).
const NAV_TEXT_X: f32 = 30.0;
/// Высота завершающей пилюли пункта навигации, px (в `anvil-ui` — текст + 12
/// по ширине и 18 по высоте, радиус — половина высоты).
const NAV_PILL_H: f32 = 18.0;
/// Зазор между стрелкой-переходом и значением в строке [`NavRows`], px
/// (`right -= 12` после значения и `arrow.left() - 6` в `anvil-ui`).
const NAV_ARROW_GAP: f32 = 6.0;
/// Зазор между значком и подписью в строке [`NavRows`], px (16 + 10 в `anvil-ui`).
const NAV_ICON_GAP: f32 = 10.0;

/// Цвет тона по палитре (как `Tone::color` в `anvil-ui` и `tone_color` в
/// `text`): нейтральный — `weak`, акцентный — `accent_text`, дальше статусные
/// токены. Дублирует помощник из `text`, потому что тот приватный модулю.
/// Цвет — не единственный носитель смысла: у точки и пилюли рядом имя и текст.
fn tone_color(palette: &Palette, tone: Tone) -> Rgba {
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

/// Единое ядро активации: обработчик, доведённый до сигнатуры с событием клика.
/// Мышь и Enter/Space приходят одним путём: GPUI 0.3 на фокусированном элементе
/// синтезирует `ClickEvent::Keyboard` при отпускании Enter/Space, поэтому
/// собственный обработчик клавиш здесь не ставится — иначе одно нажатие
/// срабатывало бы дважды. Select/Invoke из дерева доступности зовёт то же ядро.
type CoreHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Личность строки: статическая пара ([`Semantics`]) или списочная —
/// составной стабильный [`ElementId`] и владеющее имя. Оба пути дальше идут
/// через одну семантику набора, поэтому роль и имя не дублируются.
enum Identity {
    /// Одиночная строка: статические `id` и имя.
    Static(Semantics),
    /// Строка списка: `id` по префиксу и индексу или ключу, имя — владеющее.
    Owned { id: ElementId, name: SharedString },
}

/// Вид строки внутри общего ядра: обычная строка списка или пункт боковой
/// навигации ([`NavItem`]). Пункт навигации — та же строка (фокус, роль,
/// подсказка и единый канал активации), но с точкой тоном слева, завершающей
/// пилюлей справа и мягкой акцентной подложкой выбранного вместо `raised`.
enum RowKind {
    /// Строка списка: полоска 3 × 28, подпись и вторичный текст.
    List,
    /// Пункт навигации: точка `tone`, справа — завершающая пилюля, если задана.
    Nav { tone: Tone, trailing: Option<(SharedString, Tone)> },
}

/// Строка списка. Собирается конструктором, свойства ставятся цепочкой;
/// рендер — через [`RenderOnce`], как принято в GPUI 0.3. Компонент
/// контролируемый: выбранную строку и доступность хранит вид программы,
/// строка только просит активировать её через [`ListRow::on_click`].
/// Зональный обработчик расширенной строки (маска, шеврон, вторичный клик по
/// значку): без события ввода — решение «что нажать» уже принято зоной.
type ZoneHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Состояние расширения строки из [`crate::rows_ext`] (ведущий слот, вторая
/// строка, рельс, вариант поверхности). Все поля по умолчанию выключены:
/// строка без единого вызова расширения неотличима от прежней.
#[derive(Clone)]
struct ExtRowState {
    /// Растровый значок в слоте (exe/favicon/аватар).
    leading: Option<RasterIcon>,
    /// Резервировать слот-плитку, даже когда растра нет (инициал имени).
    leading_slot: bool,
    /// Сторона слота, px (плотность или явный `.icon_slot(...)`).
    icon_slot: f32,
    /// Бокс картинки в слоте, px.
    icon_box: f32,
    /// Плотность строк (пресет высот и размеров); явная высота старше её.
    density: Option<RowDensity>,
    /// Размер подписи, px; по умолчанию [`BODY`] (14).
    name_size: Option<f32>,
    /// Подпись полужирным от плотности (у выбранной — всегда так).
    name_semibold: bool,
    /// Вариант поверхности.
    variant: RowVariant,
    /// Явный inset заливки поверх варианта (групповые строки — 1).
    surface_inset: Option<f32>,
    /// Вторая строка: (текст, тон) по порядку слева направо.
    detail: Vec<(SharedString, Tone)>,
    /// Моноширинный хвост второй строки справа.
    detail_mono: Option<SharedString>,
    /// Цифра рельса.
    digit: Option<DigitMark>,
    /// Маска рельса.
    mask: Option<MaskSpec>,
    /// Шеврон рельса.
    expand: Option<ExpandMark>,
    /// Зона значка со вторичным кликом: имя для диктора (аргумент сеттера
    /// обработчика) — обязательно вместе с ним.
    icon_secondary_name: Option<SharedString>,
    /// Вторичный клик по слоту значка.
    icon_secondary: Option<ZoneHandler>,
    /// Обработчик маски.
    mask_handler: Option<ZoneHandler>,
    /// Обработчик шеврона.
    expand_handler: Option<ZoneHandler>,
}

impl Default for ExtRowState {
    fn default() -> ExtRowState {
        ExtRowState {
            leading: None,
            leading_slot: false,
            icon_slot: RowDensity::COMPACT.icon_slot,
            icon_box: RowDensity::COMPACT.icon_box,
            density: None,
            name_size: None,
            name_semibold: false,
            variant: RowVariant::Plain,
            surface_inset: None,
            detail: Vec::new(),
            detail_mono: None,
            digit: None,
            mask: None,
            expand: None,
            icon_secondary_name: None,
            icon_secondary: None,
            mask_handler: None,
            expand_handler: None,
        }
    }
}

impl ExtRowState {
    /// Использовано ли хоть одно расширение: иначе строка идёт прежним путём.
    fn active(&self) -> bool {
        self.leading.is_some()
            || self.leading_slot
            || self.density.is_some()
            || self.name_size.is_some()
            || self.variant != RowVariant::Plain
            || self.surface_inset.is_some()
            || !self.detail.is_empty()
            || self.detail_mono.is_some()
            || self.digit.is_some()
            || self.mask.is_some()
            || self.expand.is_some()
            || self.icon_secondary.is_some()
    }

    /// Собирать ли правый рельс (хоть одна из трёх зон задана). Слоты при
    /// этом резервируются все три — x текста и маски не «прыгают» от того,
    /// что у соседней строки цифра или шеврон есть, а здесь нет.
    fn rail_present(&self) -> bool {
        self.digit.is_some() || self.mask.is_some() || self.expand.is_some()
    }

    /// Вторая строка (статусы или монохвост) задана.
    fn has_detail(&self) -> bool {
        !self.detail.is_empty() || self.detail_mono.as_ref().is_some_and(|t| !t.is_empty())
    }
}

#[derive(gpui::IntoElement)]
pub struct ListRow {
    identity: Identity,
    palette: Palette,
    label: SharedString,
    secondary: Option<SharedString>,
    selected: bool,
    disabled: bool,
    focus: Option<FocusHandle>,
    height: Option<f32>,
    hint: Option<SharedString>,
    handler: Option<CoreHandler>,
    kind: RowKind,
    ext: ExtRowState,
}

impl ListRow {
    /// Строка списка: `id` узла и имя для диктора — обязательны. Подпись на
    /// экране по умолчанию совпадает с именем, вторичный текст задаётся
    /// отдельно ([`.secondary(...)`](ListRow::secondary)).
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> ListRow {
        ListRow::from_identity(Identity::Static(Semantics::interactive(id, name)), palette, SharedString::from(name))
    }

    /// Списочная строка: стабильный составной `id`
    /// ([`ElementId::named_usize`] по индексу строки или `ElementId` из
    /// строки-ключа) и владеющее имя — `String` из `format!` или
    /// [`SharedString`] как есть. Строки не утекают: имя хранится владеюще,
    /// подпись по умолчанию совпадает с ним.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> ListRow {
        let name: SharedString = name.into();
        ListRow::from_identity(Identity::Owned { id, name: name.clone() }, palette, name)
    }

    fn from_identity(identity: Identity, palette: Palette, label: SharedString) -> ListRow {
        ListRow {
            identity,
            palette,
            label,
            secondary: None,
            selected: false,
            disabled: false,
            focus: None,
            height: None,
            hint: None,
            handler: None,
            kind: RowKind::List,
            ext: ExtRowState::default(),
        }
    }

    /// Вид строки сейчас: навигационный пункт или обычная строка списка.
    fn is_nav(&self) -> bool {
        matches!(self.kind, RowKind::Nav { .. })
    }

    /// Узел строки: статический `id` как есть, списочный — составной.
    fn element_id(&self) -> ElementId {
        match &self.identity {
            Identity::Static(semantics) => ElementId::from(semantics.id().unwrap_or_default()),
            Identity::Owned { id, .. } => id.clone(),
        }
    }

    /// Имя для диктора: статическое или владеющее — вызывающему безразлично.
    /// Из подписи и вторичного текста имя не выводится никогда.
    fn accessible_name(&self) -> SharedString {
        match &self.identity {
            Identity::Static(semantics) => SharedString::from(semantics.name().unwrap_or_default()),
            Identity::Owned { name, .. } => name.clone(),
        }
    }

    /// Подпись строки слева. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> ListRow {
        self.label = label.into();
        self
    }

    /// Вторичный текст справа от подписи (состояние, источник, подпись
    /// проекта): пояснение 13 `weak`. Пустая строка означает «нет вторичного
    /// текста». Имя для диктора при этом не меняется — вызывающий составляет
    /// его сам в конструкторе.
    pub fn secondary(mut self, text: impl Into<SharedString>) -> ListRow {
        let text: SharedString = text.into();
        self.secondary = if text.is_empty() { None } else { Some(text) };
        self
    }

    /// Выбранная строка: подложка `raised`, полоска акцента слева, подпись
    /// полужирным (состояние видно и без цвета) и `aria_selected` в дереве.
    pub fn selected(mut self, selected: bool) -> ListRow {
        self.selected = selected;
        self
    }

    /// Недоступная строка: без фокуса, без остановки Tab, без курсора-руки и
    /// без обработчиков — мышь, клавиши и Select из дерева её не активируют.
    /// Подложка и полоска выбранной при этом остаются (состояние видно), а
    /// текст плоский и тихий (`faint`, как у недоступной кнопки набора).
    /// Узел с ролью, именем и выбранным состоянием в дереве остаётся.
    pub fn disabled(mut self, disabled: bool) -> ListRow {
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]). Необязательна только у
    /// отключённой строки, которая в цикл Tab не попадает.
    pub fn focus(mut self, focus: FocusHandle) -> ListRow {
        self.focus = Some(focus);
        self
    }

    /// Высота строки, px: по умолчанию [`sizes::LIST_ROW_H`] (44); строкам
    /// профиля и шага положено 52 (`docs/STYLE.md` §9a).
    pub fn height(mut self, px: f32) -> ListRow {
        self.height = Some(px);
        self
    }

    /// Подсказка при наведении. По умолчанию подсказка собирается из полного
    /// текста строки (подпись и вторичный текст через « · ») — длинная строка
    /// обрезается многоточием, а целиком читается здесь и в имени для диктора.
    /// Пустая строка подсказку отключает. Имя для диктора подсказка не меняет.
    pub fn tooltip(mut self, hint: impl Into<SharedString>) -> ListRow {
        self.hint = Some(hint.into());
        self
    }

    /// Текст подсказки сейчас: явная подсказка, иначе полный текст строки;
    /// пустой текст и явная пустая подсказка означают «подсказки нет».
    fn tooltip_text(&self) -> Option<SharedString> {
        if let Some(hint) = &self.hint {
            return if hint.is_empty() { None } else { Some(hint.clone()) };
        }
        // Расширенная строка: вторая строка в подсказке целиком (на экране
        // она может обрезаться), как вторичный текст у обычной.
        if self.ext.has_detail() && !self.label.is_empty() {
            let mut parts: Vec<String> = vec![self.label.to_string()];
            parts.extend(self.ext.detail.iter().map(|(text, _)| text.to_string()));
            if let Some(mono) = self.ext.detail_mono.as_ref().filter(|t| !t.is_empty()) {
                parts.push(mono.to_string());
            }
            let text = SharedString::from(parts.join(" · "));
            return if text.is_empty() { None } else { Some(text) };
        }
        let text = match &self.secondary {
            Some(secondary) if !secondary.is_empty() && !self.label.is_empty() => {
                SharedString::from(format!("{} · {}", self.label, secondary))
            }
            _ => self.label.clone(),
        };
        if text.is_empty() { None } else { Some(text) }
    }

    /// Обработчик активации: его зовут клик мыши, Enter/Space на
    /// сфокусированной строке и Select из дерева доступности — ровно один раз
    /// на нажатие. Обработчик ставится на вид вызывающего через `cx.listener`
    /// (обёртку над слабой ссылкой на вид), поэтому вид в ядро напрямую не
    /// попадает (`docs/GPUI-KIT.md` §3.2); событие ввода ему не передаётся —
    /// «мышиное» и «клавиатурное» нажатия для программы одинаковы.
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ListRow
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

    // ─── Расширение из `rows_ext` (см. модуль crate::rows_ext) ─────────────
    //
    // Все методы ниже — надстройка: без них строка рисуется прежним путём.
    // Общие для всех зон правила: зона не берёт фокус и остановку Tab (клик
    // по ней фокус строки не сдвигает), клик по зоне не активирует саму
    // строку, а действие доступно диктору по имени зоны через Invoke.
    // Работают только у обычной строки: у NavItem поля расширения не
    // применяются (вид пункта свой).

    /// Высота строки сейчас: явная (`.height(...)`) старше плотности, та —
    /// старше высоты второй строки (компактная плотность 52), дальше обычная.
    fn resolved_height(&self) -> f32 {
        if let Some(height) = self.height {
            return height;
        }
        if let Some(density) = self.ext.density {
            return density.browser_h;
        }
        if self.ext.has_detail() {
            return RowDensity::COMPACT.browser_h;
        }
        row_height(None)
    }

    /// Плотность строк (`RowDensity::COMPACT`/`LARGE`): высота, слот и бокс
    /// значка, размер и начертание имени — одним пресетом. Явная
    /// `.height(...)` старше плотности в любом порядке вызовов; явный
    /// `.icon_slot(...)` — только после плотности (плотность его перезапишет).
    pub fn density(mut self, density: RowDensity) -> ListRow {
        self.ext.density = Some(density);
        self.ext.icon_slot = density.icon_slot;
        self.ext.icon_box = density.icon_box;
        self.ext.name_size = Some(density.browser_name_size);
        self.ext.name_semibold = true;
        self
    }

    /// Вариант поверхности: обычная, групповая (inset 1) или отдельная
    /// карточка (заливка и кромка всегда) — см. [`RowVariant`].
    pub fn variant(mut self, variant: RowVariant) -> ListRow {
        self.ext.variant = variant;
        self
    }

    /// Явный inset заливки поверх варианта, px (у групповой строки — 1).
    pub fn surface_inset(mut self, px: f32) -> ListRow {
        self.ext.surface_inset = Some(px);
        self
    }

    /// Ведущий растровый значок в фиксированный слот: картинка вписывается в
    /// бокс плотности с сохранением пропорций, слот-плитка держит место,
    /// даже пока картинка не доехала. Без растра в слоте — инициал подписи.
    pub fn icon(mut self, icon: RasterIcon) -> ListRow {
        self.ext.leading = Some(icon);
        self.ext.leading_slot = true;
        self
    }

    /// Слот значка явного размера без картинки: плитка и инициал подписи
    /// (путь «значок ещё не загрузился» у favicon/аватара).
    pub fn icon_slot(mut self, slot: f32, bx: f32) -> ListRow {
        self.ext.leading_slot = true;
        self.ext.icon_slot = slot;
        self.ext.icon_box = bx;
        self
    }

    /// Элемент второй строки: статус слева направо, каждый — точка тоном и
    /// подпись 12,5 тем же тоном (цвет не единственный носитель — текст
    /// рядом). Несколько вызовов — несколько статусов; пустые пропускаются.
    /// Имя для диктора при этом не меняется: составляйте его через
    /// [`crate::rows_ext::row_accessible_name`]. Заданная вторая строка
    /// старше вторичного текста [`.secondary(...)`](ListRow::secondary):
    /// оба сразу ставить нельзя (в релизе вторичный текст не рисуется —
    /// только debug_assert в рендере).
    pub fn detail(mut self, text: impl Into<SharedString>, tone: Tone) -> ListRow {
        let text: SharedString = text.into();
        if !text.is_empty() {
            self.ext.detail.push((text, tone));
        }
        self
    }

    /// Моноширинный хвост второй строки справа (время, размер) — не шире
    /// 150 px и с зазором 12 от статусов, как `mono` в egui-`two_line_text`.
    pub fn detail_mono(mut self, text: impl Into<SharedString>) -> ListRow {
        let text: SharedString = text.into();
        self.ext.detail_mono = if text.is_empty() { None } else { Some(text) };
        self
    }

    /// Цифра рельса 1–9: на экране только цифра, подпись целиком — в
    /// подсказке зоны и (через [`crate::rows_ext::row_accessible_name`]) в
    /// имени строки. Текст подписи собирает вызывающий. Диапазон 1–9 —
    /// `debug_assert` конструктора: вне его в релизе цифра просто не влезет
    /// в колонку 20 px.
    pub fn digit(mut self, value: usize, label: impl Into<SharedString>) -> ListRow {
        self.ext.digit = Some(DigitMark::new(value, label));
        self
    }

    /// Маска приватного запуска: состояние, имя и подсказка — в [`MaskSpec`].
    /// Обработчик — [`ListRow::on_mask_click`]; без него (а также у
    /// выключенной маски и на отключённой строке) зона — только глиф с
    /// подсказкой и роль `Button` в дереве не получает (см. модуль
    /// [`crate::rows_ext`]).
    pub fn mask(mut self, mask: MaskSpec) -> ListRow {
        self.ext.mask = Some(mask);
        self
    }

    /// Шеврон раскрытия: раскрытое состояние и подпись для диктора.
    /// Обработчик — [`ListRow::on_expand_click`]; без него шеврон — только
    /// глиф без роли кнопки в дереве (как маска выше).
    pub fn expand(mut self, expanded: bool, label: impl Into<SharedString>) -> ListRow {
        self.ext.expand = Some(ExpandMark::new(expanded, label));
        self
    }

    /// Вторичный клик по слоту значка (в окне выбора — папка программы):
    /// имя зоны для диктора обязательно аргументом, обработчик —
    /// [`ListRow::on_icon_secondary_click`]. Зона получает его только вместе
    /// с обработчиком и только когда слот виден.
    pub fn icon_secondary_name(mut self, name: impl Into<SharedString>) -> ListRow {
        self.ext.icon_secondary_name = Some(name.into());
        self
    }

    /// Обработчик вторичного клика по слоту значка: срабатывает от правого
    /// клика мышью по слоту и Invoke из дерева — ровно раз на нажатие, выбор
    /// строки при этом не меняется.
    pub fn on_icon_secondary_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ListRow
    where
        V: 'static,
    {
        self.ext.icon_secondary = Some(zone_core(cx, handler));
        self
    }

    /// Обработчик маски рельса: клик мыши по зоне или Invoke по её имени —
    /// ровно раз на нажатие; строку при этом не активирует и фокуса не берёт.
    pub fn on_mask_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ListRow
    where
        V: 'static,
    {
        self.ext.mask_handler = Some(zone_core(cx, handler));
        self
    }

    /// Обработчик шеврона рельса: клик мыши по зоне — ровно раз на нажатие;
    /// строку при этом не активирует и фокуса не берёт. Диктору зона видна
    /// с состоянием `expanded` (на Windows — ExpandCollapsePattern);
    /// Expand/Collapse и Click из дерева зовут этот же обработчик (диктор
    /// шлёт Expand свёрнутому, Collapse — раскрытому).
    pub fn on_expand_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> ListRow
    where
        V: 'static,
    {
        self.ext.expand_handler = Some(zone_core(cx, handler));
        self
    }
}

/// Общее ядро зонального обработчика: вид вызывающего через слабую ссылку
/// (тот же приём, что блок [`NavRows::on_activate`]), событие ввода не
/// передаётся — «мышиное» и дикторское нажатия для программы одинаковы.
fn zone_core<V>(cx: &Context<V>, handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static) -> ZoneHandler
where
    V: 'static,
{
    let handler = Rc::new(RefCell::new(handler));
    let view = cx.entity().downgrade();
    Rc::new(move |window, cx| {
        let handler = Rc::clone(&handler);
        let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, window, cx));
    })
}

/// Пункт боковой навигации (`nav_item` в `anvil-ui`): точка тоном слева, имя,
/// завершающая пилюля справа; у выбранного — мягкий акцент и полоска слева.
/// Высота фиксирована 34 ([`sizes::NAV_BAR_H`], «строка навигации» в
/// `docs/STYLE.md` §4.2) — своей высоты у пункта нет.
///
/// Собирается поверх ядра [`ListRow`] (фокус, роль и выбор в дереве, курсор,
/// подсказка и единый канал активации — общие), вид отличается только
/// подписью: точка и пилюля вместо вторичного текста, подложка выбранного —
/// `soft(accent)` вместо `raised`, полоска 3 × 18 вместо 3 × 28. Стрелки
/// ↑/↓ по панели ходят у вызывающего (как у строки списка): пункт соседей
/// не знает. Группой с собственными стрелками служат [`NavRows`].
#[derive(gpui::IntoElement)]
pub struct NavItem {
    row: ListRow,
}

impl NavItem {
    /// Пункт навигации: `id` узла, имя для диктора и тон точки обязательны.
    /// Подпись на экране по умолчанию совпадает с именем.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, tone: Tone) -> NavItem {
        NavItem::at(palette, ElementId::from(id), name, tone)
    }

    /// Пункт навигации в списке: стабильный составной `id`
    /// ([`ElementId::named_usize`] по индексу или из ключа) и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, tone: Tone) -> NavItem {
        let mut row = ListRow::at(palette, id, name);
        row.kind = RowKind::Nav { tone, trailing: None };
        row.height = Some(sizes::NAV_BAR_H);
        NavItem { row }
    }

    /// Подпись слева от завершающей пилюли. Имя для диктора остаётся
    /// аргументом конструктора и из подписи не выводится никогда.
    pub fn label(mut self, label: impl Into<SharedString>) -> NavItem {
        self.row = self.row.label(label);
        self
    }

    /// Завершающая пилюля справа: короткий текст («3», «+4», «CI») тоном,
    /// подложка — `badge_fill` тона, высота 18. Пустой текст означает
    /// «пилюли нет». Смысл тона не только цветом: текст пилюли обязан
    /// читаться и без цвета, имя для диктора составляет вызывающий.
    pub fn trailing(mut self, text: impl Into<SharedString>, tone: Tone) -> NavItem {
        let text: SharedString = text.into();
        self.row.kind = RowKind::Nav {
            tone: match self.row.kind {
                RowKind::Nav { tone, .. } => tone,
                RowKind::List => Tone::Neutral,
            },
            trailing: if text.is_empty() { None } else { Some((text, tone)) },
        };
        self
    }

    /// Выбранный пункт: подложка `soft(accent)`, полоска слева, подпись
    /// полужирным и `aria_selected` в дереве — состояние видно и без цвета.
    pub fn selected(mut self, selected: bool) -> NavItem {
        self.row = self.row.selected(selected);
        self
    }

    /// Недоступный пункт: без фокуса, без курсора-руки и без обработчиков;
    /// текст, точка и пилюля плоские (`faint`), подложка с полоской
    /// выбранного остаются. Узел с ролью, именем и выбранным состоянием —
    /// в дереве.
    pub fn disabled(mut self, disabled: bool) -> NavItem {
        self.row = self.row.disabled(disabled);
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида. Необязательна
    /// только у отключённого пункта.
    pub fn focus(mut self, focus: FocusHandle) -> NavItem {
        self.row = self.row.focus(focus);
        self
    }

    /// Подсказка при наведении; по умолчанию — полный текст пункта (подпись).
    /// Пустая строка подсказку отключает.
    pub fn tooltip(mut self, hint: impl Into<SharedString>) -> NavItem {
        self.row = self.row.tooltip(hint);
        self
    }

    /// Обработчик активации: клик мыши, Enter/Space и Select из дерева —
    /// ровно один раз на нажатие (общее ядро [`ListRow::on_click`]).
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> NavItem
    where
        V: 'static,
    {
        self.row = self.row.on_click(cx, handler);
        self
    }
}

impl RenderOnce for NavItem {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.row.into_any_element()
    }
}

/// Одна строка-переход блока [`NavRows`] (`nav_rows` в `anvil-ui`): значок
/// слева, подпись, значение справа и стрелка ›. Имя для диктора — обязательный
/// аргумент конструктора, подпись по умолчанию совпадает с ним; при значении
/// вызывающий составляет имя сам (обычно `format!("{label} · {value}")`), как
/// собирал `said` в egui-наборе.
#[derive(Debug, Clone, PartialEq)]
pub struct NavRowOption {
    label: SharedString,
    name: SharedString,
    icon: Option<Icon>,
    value: SharedString,
    disabled: bool,
    hint: Option<SharedString>,
}

impl NavRowOption {
    /// Строка с именем `name` для диктора; подпись — то же имя, значения нет.
    pub fn new(name: impl Into<SharedString>) -> NavRowOption {
        let name: SharedString = name.into();
        NavRowOption {
            label: name.clone(),
            name,
            icon: None,
            value: SharedString::default(),
            disabled: false,
            hint: None,
        }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> NavRowOption {
        self.label = label.into();
        self
    }

    /// Значок слева от подписи (16, `weak`, под курсором — `text`).
    /// Значки — у всех строк блока или ни у одной (`debug_assert` в [`NavRows::new`]).
    pub fn icon(mut self, icon: Icon) -> NavRowOption {
        self.icon = Some(icon);
        self
    }

    /// Значение справа от подписи (13 `weak`): счётчик, имя текущего и т. п.
    /// Пустая строка означает «значения нет».
    pub fn value(mut self, value: impl Into<SharedString>) -> NavRowOption {
        self.value = value.into();
        self
    }

    /// Недоступная строка: видна (`faint`), но без фокуса и обработчиков —
    /// стрелки её пропускают, клик и Select не срабатывают.
    pub fn disabled(mut self, disabled: bool) -> NavRowOption {
        self.disabled = disabled;
        self
    }

    /// Подсказка при наведении. По умолчанию собирается из полного текста
    /// строки (подпись и значение через « · »). Пустая строка отключает.
    pub fn tooltip(mut self, hint: impl Into<SharedString>) -> NavRowOption {
        self.hint = Some(hint.into());
        self
    }

    /// Текст подсказки сейчас: явная подсказка, иначе полный текст строки;
    /// пустой текст и явная пустая подсказка означают «подсказки нет».
    fn tooltip_text(&self) -> Option<SharedString> {
        if let Some(hint) = &self.hint {
            return if hint.is_empty() { None } else { Some(hint.clone()) };
        }
        let text = if !self.value.is_empty() && !self.label.is_empty() {
            SharedString::from(format!("{} · {}", self.label, self.value))
        } else {
            self.label.clone()
        };
        if text.is_empty() { None } else { Some(text) }
    }
}

/// Единое ядро активации блока [`NavRows`]: получает индекс строки.
/// Все каналы (мышь, Enter/Space через синтезированный клик GPUI, Invoke)
/// идут сюда через [`fires`], поэтому двойной активации быть не может.
type NavCore = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Куда ведёт клавиша в блоке строк: следующий/предыдущий включённый переход
/// или край. Enter/Space сюда нет сознательно: их клик синтезирует GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavDirection {
    Next,
    Prev,
    First,
    Last,
}

/// Направление по имени клавиши: вертикальный блок слушает только ↑/↓ и Home/End.
fn nav_key_direction(key: &str) -> Option<NavDirection> {
    match key {
        "down" | "arrowdown" => Some(NavDirection::Next),
        "up" | "arrowup" => Some(NavDirection::Prev),
        "home" => Some(NavDirection::First),
        "end" => Some(NavDirection::Last),
        _ => None,
    }
}

/// Первый (или последний) включённый переход; `None` — включённых нет.
fn nav_edge(disabled: &[bool], forward: bool) -> Option<usize> {
    if forward { disabled.iter().position(|d| !d) } else { disabled.iter().rposition(|d| !d) }
}

/// Следующий/предыдущий включённый переход от `from` по кругу, пропуская
/// отключённые. `from` вне диапазона — первый/последний включённый.
fn nav_arrow_target(disabled: &[bool], from: usize, direction: NavDirection) -> Option<usize> {
    let len = disabled.len();
    if len == 0 || disabled.iter().all(|d| *d) {
        return None;
    }
    match direction {
        NavDirection::First => return nav_edge(disabled, true),
        NavDirection::Last => return nav_edge(disabled, false),
        _ => {}
    }
    if from >= len {
        return nav_edge(disabled, direction == NavDirection::Next);
    }
    for distance in 1..=len {
        let index =
            if direction == NavDirection::Next { (from + distance) % len } else { (from + len - distance % len) % len };
        if !disabled[index] {
            return Some(index);
        }
    }
    None
}

/// Стабильный `id` строки блока: префикс общий, индекс по позиции — перестройка
/// той же строки даёт тот же `id` (фокус и состояние GPUI не прыгают).
fn nav_row_id(prefix: &str, index: usize) -> ElementId {
    ElementId::named_usize(prefix, index)
}

/// Значки либо у всех строк, либо ни у одной (правило `nav_rows` в `anvil-ui`).
fn nav_icons_homogeneous(rows: &[NavRowOption]) -> bool {
    rows.iter().all(|row| row.icon.is_some()) || rows.iter().all(|row| row.icon.is_none())
}

/// Группа имён hover-слоя значка строки: имя выводится из её стабильного `id`.
fn nav_icon_group_name(id: &ElementId) -> SharedString {
    SharedString::from(format!("nav-row-{id}"))
}

/// Блок переходов на другие страницы (`nav_rows` в `anvil-ui`): рамка `border`
/// скругления 10, строки по 40 ([`sizes::NAV_ROW_H`]) через черту `border` с
/// отступом 12, в строке значок 16 (`weak`, под курсором `text`), подпись 14
/// `text`, значение справа 13 `weak` (пустое — нет) и стрелка › `weak`;
/// под курсором — `hover`. Значки — у всех строк или ни у одной.
///
/// Компонент контролируемый и без состояния выбора: строки — переходы, а не
/// выбор; активация уходит вызывающему индексом через [`NavRows::on_activate`].
/// ↑/↓ и Home/End двигают только фокус (по кругу, пропуская отключённые) —
/// открытие страницы стрелкой было бы сюрпризом; Enter/Space, клик и Invoke
/// активируют сфокусированную строку ровно один раз.
#[derive(gpui::IntoElement)]
pub struct NavRows {
    palette: Palette,
    id: &'static str,
    rows: Vec<NavRowOption>,
    handles: Vec<FocusHandle>,
    core: Option<NavCore>,
}

impl NavRows {
    /// Блок переходов: палитра, стабильный префикс `id` строк и сами строки
    /// обязательны. Имени у блока нет: рамка не интерактивна, в дереве
    /// доступности живут только строки с ролью кнопки и своими именами.
    pub fn new(palette: Palette, id: &'static str, rows: Vec<NavRowOption>) -> NavRows {
        debug_assert!(nav_icons_homogeneous(&rows), "значки — у всех переходов или ни у одного");
        NavRows { palette, id, rows, handles: Vec::new(), core: None }
    }

    /// Ручка фокуса на каждую строку, по числу строк (`tab_stop_handle` из
    /// состояния вида). У отключённой строки ручка не используется.
    pub fn focus_handles(mut self, handles: Vec<FocusHandle>) -> NavRows {
        self.handles = handles;
        self
    }

    /// Обработчик активации: получает индекс строки один раз на нажатие —
    /// от клика мыши, Enter/Space на сфокусированной строке и Invoke из
    /// дерева доступности. Отключённая строка обработчик не зовёт.
    pub fn on_activate<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
    ) -> NavRows
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let view = cx.entity().downgrade();
        self.core = Some(Rc::new(move |index, window, cx| {
            let handler = Rc::clone(&handler);
            let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, index, window, cx));
        }));
        self
    }
}

impl RenderOnce for NavRows {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        debug_assert!(nav_icons_homogeneous(&self.rows), "значки — у всех переходов или ни у одного");
        let icons = self.rows.iter().any(|row| row.icon.is_some());
        let disabled_flags: Vec<bool> = self.rows.iter().map(|row| row.disabled).collect();
        let flags = Rc::new(disabled_flags);
        let handles = Rc::new(self.handles.clone());

        let mut block =
            div().flex().flex_col().rounded(sizes::px(sizes::RADIUS_CARD)).border_1().border_color(col(palette.border));
        // Поля внутри нет: рамка GPUI рисуется внутри высоты блока, и
        // итог — как в egui: n×41−1 (строки 40 через черту 1). Лишнее
        // поле 1 сверху и снизу давало +2px к высоте блока.

        for (index, row) in self.rows.iter().enumerate() {
            debug_assert!(
                row.disabled || handles.get(index).is_some(),
                "строка {} блока {} без ручки фокуса: передайте .focus_handles(tab_stop_handle на каждую строку)",
                nav_row_id(self.id, index),
                self.id
            );
            if index > 0 {
                block = block.child(div().h(sizes::px(1.0)).mx(sizes::px(PAD_X)).flex_none().bg(col(palette.border)));
            }
            let enabled = !row.disabled;
            let id = nav_row_id(self.id, index);
            let group_name = nav_icon_group_name(&id);
            let label_fg = if enabled { palette.text } else { palette.faint };
            let value_fg = if enabled { palette.weak } else { palette.faint };
            let icon_fg = if enabled { palette.weak } else { palette.faint };

            let mut element = div()
                .id(id.clone())
                .role(Role::Button)
                .aria_label(row.name.clone())
                .w_full()
                .h(sizes::px(sizes::NAV_ROW_H))
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .px(sizes::px(PAD_X))
                .rounded(sizes::px(sizes::RADIUS_CONTROL))
                .border_1()
                .border_color(col(TRANSPARENT));

            if icons {
                // Место значка есть у всех строк блока (16 + зазор 10), даже
                // если значка у этой строки нет: подписи стоят на одной вертикали.
                let slot = div()
                    .w(sizes::px(sizes::ICON_IN_CONTROL))
                    .h(sizes::px(sizes::ICON_IN_CONTROL))
                    .flex_none()
                    .relative();
                let slot = match (row.icon, enabled) {
                    (Some(icon), true) => {
                        slot.child(icon.element(sizes::px(sizes::ICON_IN_CONTROL), col(icon_fg))).child(
                            div()
                                .absolute()
                                .inset_0()
                                .opacity(0.0)
                                .group_hover(group_name.clone(), |style| style.opacity(1.0))
                                .child(icon.element(sizes::px(sizes::ICON_IN_CONTROL), col(palette.text))),
                        )
                    }
                    (Some(icon), false) => slot.child(icon.element(sizes::px(sizes::ICON_IN_CONTROL), col(icon_fg))),
                    (None, _) => slot,
                };
                element = element.child(slot);
            }

            element = element.child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .ml(sizes::px(if icons { NAV_ICON_GAP } else { 0.0 }))
                    .font(BODY.font())
                    .text_size(BODY.size_px())
                    .text_color(col(label_fg))
                    .child(row.label.clone()),
            );
            if !row.value.is_empty() {
                element = element.child(
                    div()
                        .flex_none()
                        .min_w(sizes::px(0.0))
                        .truncate()
                        .ml(sizes::px(PAD_X))
                        .font(NOTE.font())
                        .text_size(NOTE.size_px())
                        .text_color(col(value_fg))
                        .child(row.value.clone()),
                );
            }
            element = element.child(
                div()
                    .flex_none()
                    .ml(sizes::px(NAV_ARROW_GAP))
                    .child(Icon::ArrowRight.element(sizes::px(sizes::ICON_IN_CONTROL), col(icon_fg))),
            );

            if enabled {
                element = element.group(group_name.clone());
                if let Some(handle) = handles.get(index) {
                    element = element.focusable().track_focus(handle);
                }
                element = element
                    .cursor_pointer()
                    .hover(move |style| style.bg(col(palette.hover)))
                    .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
                if fires(true, self.core.is_some()) {
                    let core = self.core.clone().expect("fires без обработчика не срабатывает");
                    let on_click = Rc::clone(&core);
                    element = element.on_click(move |_event, window, cx| on_click(index, window, cx));
                    let on_invoke = Rc::clone(&core);
                    element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                        on_invoke(index, window, cx);
                    });
                }
                // Стрелки двигают только фокус: переход открывает Enter/Space
                // или клик, а не сама навигация по блоку.
                let key_flags = Rc::clone(&flags);
                let key_handles = Rc::clone(&handles);
                element = element.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let Some(direction) = nav_key_direction(&event.keystroke.key) else { return };
                    let Some(target) = nav_arrow_target(&key_flags, index, direction) else { return };
                    if let Some(handle) = key_handles.get(target) {
                        handle.focus(window, cx);
                    }
                });
            }

            if let Some(hint) = row.tooltip_text() {
                element = element
                    .tooltip(move |_window, cx| AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette })));
            }
            block = block.child(element);
        }
        block
    }
}

/// Состояние строки для разрешения цветов. Выбранная строку курсор не меняет:
/// у неё подложка `raised` и под курсором, как у выбранной в `anvil-ui`
/// (ветка выбранной там проверяется раньше наведения).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Normal,
    Hover,
}

/// Цвета одного состояния строки. `fill = None` — прозрачный фон (строка
/// лежит на фоне родителя), `bar = None` — полоски нет, место под неё
/// сохраняется прозрачным, чтобы текст выбранных и обычных строк стоял на
/// одной вертикали.
#[derive(Debug, Clone, Copy, PartialEq)]
struct RowStyle {
    fill: Option<Rgba>,
    bar: Option<Rgba>,
    /// Высота полоски: у строки списка 28, у пункта навигации — 18.
    bar_h: f32,
    label_fg: Rgba,
    secondary_fg: Rgba,
    semibold: bool,
    /// Цвет точки пункта навигации; у обычной строки точки нет.
    dot: Option<Rgba>,
    /// Завершающая пилюля пункта навигации: (текст, подложка); у обычной строки её нет.
    trailing: Option<(Rgba, Rgba)>,
}

/// Прозрачный цвет: подложка обычной строки и место полоски без выбора.
const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

/// Сработает ли строка сейчас: включена и обработчик поставлен. Один
/// предикат на все каналы (клик мыши, синтезированный клик клавиатуры,
/// Select из дерева) — отключённая строка не слушает ни один.
fn fires(enabled: bool, has_handler: bool) -> bool {
    enabled && has_handler
}

/// Цвета состояния строки. Отключённая: текст `faint` всегда; подложка
/// `raised` и полоска акцента остаются только у выбранной — состояние не
/// должно пропадать из-за недоступности.
fn resolve(p: &Palette, selected: bool, enabled: bool, state: State) -> RowStyle {
    if !enabled {
        return RowStyle {
            fill: if selected { Some(p.raised) } else { None },
            bar: if selected { Some(p.accent) } else { None },
            bar_h: BAR_H,
            label_fg: p.faint,
            secondary_fg: p.faint,
            semibold: false,
            dot: None,
            trailing: None,
        };
    }
    if selected {
        // Под курсором выбранная не меняется: её состояние уже показано.
        return RowStyle {
            fill: Some(p.raised),
            bar: Some(p.accent),
            bar_h: BAR_H,
            label_fg: p.text,
            secondary_fg: p.weak,
            semibold: true,
            dot: None,
            trailing: None,
        };
    }
    let fill = match state {
        State::Normal => None,
        State::Hover => Some(p.hover),
    };
    RowStyle {
        fill,
        bar: None,
        bar_h: BAR_H,
        label_fg: p.text,
        secondary_fg: p.weak,
        semibold: false,
        dot: None,
        trailing: None,
    }
}

/// Цвета пункта навигации (`nav_item` в `anvil-ui`): выбранный — мягкая
/// акцентная подложка `soft(accent)` и полоска 3 × 18, под курсором обычный —
/// `hover`, выбранный под курсором не меняется (ветка выбранного старше).
/// Точка и завершающая пилюля красятся тоном; у отключённого всё плоское и
/// `faint`, но подложка с полоской выбранного остаются — состояние видно.
fn resolve_nav(
    p: &Palette,
    selected: bool,
    enabled: bool,
    state: State,
    tone: Tone,
    trailing_tone: Option<Tone>,
) -> RowStyle {
    let tone_fg = tone_color(p, tone);
    let trailing = trailing_tone.map(|t| {
        let fg = if enabled { tone_color(p, t) } else { p.faint };
        (fg, p.badge_fill(fg))
    });
    if !enabled {
        return RowStyle {
            fill: if selected { Some(p.soft(p.accent)) } else { None },
            bar: if selected { Some(p.accent) } else { None },
            bar_h: NAV_BAR_H,
            label_fg: p.faint,
            secondary_fg: p.faint,
            semibold: false,
            dot: Some(p.faint),
            trailing,
        };
    }
    if selected {
        return RowStyle {
            fill: Some(p.soft(p.accent)),
            bar: Some(p.accent),
            bar_h: NAV_BAR_H,
            label_fg: p.text,
            secondary_fg: p.weak,
            semibold: true,
            dot: Some(tone_fg),
            trailing,
        };
    }
    let fill = match state {
        State::Normal => None,
        State::Hover => Some(p.hover),
    };
    RowStyle {
        fill,
        bar: None,
        bar_h: NAV_BAR_H,
        label_fg: p.text,
        secondary_fg: p.weak,
        semibold: false,
        dot: Some(tone_fg),
        trailing,
    }
}

/// Высота строки к рендеру: заданная вызывающим или обычная [`sizes::LIST_ROW_H`].
fn row_height(custom: Option<f32>) -> f32 {
    custom.unwrap_or(sizes::LIST_ROW_H)
}

/// Цвет GPUI из канала палитры (как `col` в кнопках набора).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Подсказка строки: всплывающий слой (`popup` + `border_strong`, радиус
/// карточки), как у подсказки кнопки-значка в наборе. Вид маленький и глупый:
/// палитру и полный текст несёт с собой.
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
            .font(BODY.font())
            .text_size(BODY.size_px())
            .text_color(col(self.palette.text))
            .child(self.text.clone())
    }
}

impl RenderOnce for ListRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.disabled || self.focus.is_some(),
            "строка {} без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))",
            self.element_id()
        );
        let palette = self.palette;
        let enabled = !self.disabled;
        let height = self.resolved_height();
        debug_assert!(height > 0.0, "строка {}: высота должна быть больше нуля", self.element_id());
        debug_assert!(
            !(self.ext.has_detail() && self.secondary.is_some()),
            "строка {}: вторая строка (.detail) и вторичный текст (.secondary) взаимоисключающи — обычный текст справа не рисуется при двух строках",
            self.element_id()
        );

        let id = self.element_id();
        let name = self.accessible_name();
        debug_assert!(!name.is_empty(), "строка без имени для диктора");
        let selected = self.selected;

        let mut element = div().id(id);
        element = match (&self.focus, enabled) {
            (Some(focus), true) => element
                .role(Role::ListItem)
                .aria_label(name.clone())
                .aria_selected(selected)
                .focusable()
                .track_focus(focus),
            // Отключённая (или без ручки в релизе): роль, имя и выбранное
            // состояние остаются, фокуса и остановки Tab нет — в цикл строка
            // не попадает.
            _ => element.role(Role::ListItem).aria_label(name.clone()).aria_selected(selected),
        };

        let base = match &self.kind {
            RowKind::List => resolve(&palette, selected, enabled, State::Normal),
            RowKind::Nav { tone, trailing } => {
                resolve_nav(&palette, selected, enabled, State::Normal, *tone, trailing.as_ref().map(|(_, t)| *t))
            }
        };
        let label_role: TextRole = if base.semibold { TextRole::semibold(BODY.size) } else { BODY };

        // Расширение (rows_ext) активно только у обычной строки и только
        // когда задано хоть что-то: иначе путь ниже — прежний, байт в байт.
        let ext_active = self.ext.active() && !self.is_nav();
        let surface = if ext_active {
            surface_spec(self.ext.variant, &palette, selected, enabled)
        } else {
            surface_spec(RowVariant::Plain, &palette, selected, enabled)
        };
        let inset = if ext_active { self.ext.surface_inset.unwrap_or(surface.inset) } else { 0.0 };
        let corner = if ext_active { surface.corner } else { sizes::RADIUS_CONTROL };
        let fill_rest = if ext_active { surface.fill } else { base.fill };
        let stroke_rest = if ext_active { surface.stroke } else { None };
        // Под курсором: выбранная не меняется; карточка и остальные — hover.
        let hover_fill_ext: Option<Rgba> = if selected { fill_rest } else { Some(palette.hover) };
        let rail_present = ext_active && self.ext.rail_present();

        // Подпись обрежется многоточием, а не перенесётся и не раздвинёт
        // строку: `min_w(0)` даёт колонкам сжиматься, подпись уступает первой.
        let mut content = div()
            .flex_1()
            .min_w(sizes::px(0.0))
            .flex()
            .flex_row()
            .items_center()
            // У навигации зазоры свои (точка→подпись 9, подпись→пилюля от
            // правого поля 10): общий gap 8 отключён, расстояния задаёт ml ниже.
            // У расширенной строки зазоры тоже свои (слот→текст 8, зоны рельса).
            .gap(sizes::px(if self.is_nav() || ext_active { 0.0 } else { sizes::GAP_X }))
            .pl(sizes::px(if self.is_nav() {
                NAV_DOT_CENTER_X - NAV_DOT_BOX / 2.0 - BAR_W
            } else if ext_active {
                // Слот/текст от левого края поверхности, как `rect.left() + 12`
                // в egui: полоска у расширенной строки — поверх, не в потоке.
                ICON_PAD_X
            } else {
                PAD_X
            }))
            .pr(sizes::px(if self.is_nav() && base.trailing.is_some() {
                10.0
            } else if rail_present {
                RAIL_RIGHT_RESERVE
            } else {
                PAD_X
            }));
        if ext_active {
            // Контейнер на всю высоту строки: цифра и зоны рельса центрируются
            // по строке (как `rect.center()` в egui), а не по текстовому блоку.
            content = content.h_full();
        }
        if self.is_nav() {
            // Точка тоном: центр в 16 от левого края (полоска 3 + поле 8 +
            // половина коробки 10), подпись — в 30 (коробка + зазор 9).
            if let Some(dot) = base.dot {
                content = content.child(
                    div()
                        .w(sizes::px(NAV_DOT_BOX))
                        .h(sizes::px(NAV_DOT_BOX))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .child(
                            div()
                                .w(sizes::px(NAV_DOT_RADIUS * 2.0))
                                .h(sizes::px(NAV_DOT_RADIUS * 2.0))
                                .rounded(sizes::px(NAV_DOT_RADIUS))
                                .bg(col(dot)),
                        ),
                );
            }
            content = content.child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .ml(sizes::px(NAV_TEXT_X - NAV_DOT_CENTER_X - NAV_DOT_BOX / 2.0))
                    .font(label_role.font())
                    .text_size(label_role.size_px())
                    .text_color(col(base.label_fg))
                    .child(self.label.clone()),
            );
            if let RowKind::Nav { trailing: Some((text, _)), .. } = &self.kind
                && let Some((fg, fill)) = base.trailing
            {
                let pill_role = TextRole::semibold(11.5);
                content = content.child(
                    div()
                        .h(sizes::px(NAV_PILL_H))
                        .px(sizes::px(6.0))
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .whitespace_nowrap()
                        .rounded(sizes::px(NAV_PILL_H / 2.0))
                        .bg(col(fill))
                        .font(pill_role.font())
                        .text_size(pill_role.size_px())
                        .text_color(col(fg))
                        .child(text.clone()),
                );
            }
        } else if ext_active {
            // ─── Расширенная строка: слот, текстовый столбец, рельс ───
            // Ведущий слот фиксированного размера: плитка всегда, картинка —
            // в бокс с сохранением пропорций, без картинки — инициал подписи.
            if self.ext.leading_slot || self.ext.leading.is_some() {
                let slot = sizes::px(self.ext.icon_slot);
                let bx = sizes::px(self.ext.icon_box);
                let tile_fg = if enabled { palette.weak } else { palette.faint };
                let mut slot_el = div()
                    .id(ElementId::from(format!("{}-icon", self.element_id())))
                    .w(slot)
                    .h(slot)
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(sizes::px(sizes::RADIUS_CONTROL))
                    .bg(col(tile_fill(&palette)));
                match self.ext.leading.clone() {
                    Some(icon) => {
                        slot_el = slot_el.child(icon.element().w(bx).h(bx).object_fit(ObjectFit::Contain));
                    }
                    None => {
                        let initial: String =
                            self.label.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
                        if !initial.is_empty() {
                            let role = TextRole::semibold(self.ext.icon_box * 0.5);
                            slot_el = slot_el.child(
                                div()
                                    .font(role.font())
                                    .text_size(role.size_px())
                                    .text_color(col(tile_fg))
                                    .child(initial),
                            );
                        }
                    }
                }
                // Вторичный клик по слоту — своя зона без фокуса: отпускание
                // правой кнопки останавливает распространение, строку не
                // выбирает (см. зоны рельса ниже про тот же приём).
                if enabled
                    && let (Some(zone_name), Some(handler)) = (&self.ext.icon_secondary_name, &self.ext.icon_secondary)
                {
                    let handler = Rc::clone(handler);
                    let on_activate = Rc::clone(&handler);
                    slot_el = slot_el
                        .role(Role::Button)
                        .aria_label(zone_name.clone())
                        .cursor_pointer()
                        .on_mouse_up(MouseButton::Right, move |_event: &MouseUpEvent, window, cx| {
                            cx.stop_propagation();
                            handler(window, cx);
                        })
                        .on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                            on_activate(window, cx);
                        });
                }
                content = content.child(slot_el).child(div().w(sizes::px(ICON_TEXT_GAP)).flex_none());
            }

            // Текстовый столбец: имя сверху, вторая строка (статусы и моно) —
            // ниже одной метрикой 16 с зазором 2, как `two_line_text` в egui.
            // Без второй строки имя одно и центрируется рядком.
            let name_size = self.ext.name_size.unwrap_or(BODY.size);
            let name_semibold = base.semibold || self.ext.name_semibold;
            let name_role: TextRole =
                if name_semibold { TextRole::semibold(name_size) } else { TextRole::new(name_size) };
            let mut text_col = div()
                .flex_1()
                .min_w(sizes::px(0.0))
                .flex()
                .flex_col()
                .justify_center()
                .gap(sizes::px(if self.ext.has_detail() { DETAIL_GAP } else { 0.0 }));
            text_col = text_col.child(
                div()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .font(name_role.font())
                    .text_size(name_role.size_px())
                    .text_color(col(base.label_fg))
                    .child(self.label.clone()),
            );
            if self.ext.has_detail() {
                let detail_role = TextRole::new(12.5);
                let mut second = div().h(sizes::px(DETAIL_H)).min_w(sizes::px(0.0)).flex().flex_row().items_center();
                for (index, (text, tone)) in self.ext.detail.iter().enumerate() {
                    let fg = detail_color(&palette, *tone, enabled);
                    second = second.child(
                        div()
                            .flex_none()
                            .min_w(sizes::px(0.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .ml(sizes::px(if index == 0 { 0.0 } else { 10.0 }))
                            .child(
                                div()
                                    .w(sizes::px(5.0))
                                    .h(sizes::px(5.0))
                                    .flex_none()
                                    .rounded(sizes::px(crate::rows_ext::DETAIL_DOT_R))
                                    .bg(col(fg)),
                            )
                            .child(
                                div()
                                    .min_w(sizes::px(0.0))
                                    .truncate()
                                    .ml(sizes::px(6.0))
                                    .font(detail_role.font())
                                    .text_size(detail_role.size_px())
                                    .text_color(col(fg))
                                    .child(text.clone()),
                            ),
                    );
                }
                if let Some(mono) = self.ext.detail_mono.as_ref().filter(|t| !t.is_empty()) {
                    second = second.child(
                        div()
                            .flex_none()
                            .min_w(sizes::px(0.0))
                            .max_w(sizes::px(DETAIL_MONO_MAX_W))
                            .truncate()
                            .ml_auto()
                            .pl(sizes::px(DETAIL_MONO_GAP))
                            .font(MONO.font())
                            .text_size(MONO.size_px())
                            .text_color(col(if enabled { palette.weak } else { palette.faint }))
                            .child(mono.clone()),
                    );
                }
                text_col = text_col.child(second);
            }
            content = content.child(text_col);

            // Правый рельс: слоты закреплены (reserve + шеврон 28 + 4 + маска
            // 32 + 4 + цифра 20 + 8 до текста) — отсутствующая зона место не
            // сдвигает. Зоны без фокуса и Tab: фокус строки клик по рельсу
            // не уводит, а клик зоны строку не активирует (`stop_propagation`
            // на отпускании мыши — всплытие идёт от зоны к строке).
            if rail_present {
                let mut rail = div().flex_none().flex().flex_row().items_center();

                // Цифра: декоративный текст; полное имя — подсказка зоны и
                // часть имени строки (row_accessible_name у вызывающего).
                {
                    let digit_fg = if enabled { palette.weak } else { palette.faint };
                    let digit_role = TextRole::mono(13.0);
                    let mut digit_el = div()
                        .id(ElementId::from(format!("{}-digit", self.element_id())))
                        .w(sizes::px(RAIL_DIGIT_W))
                        .h_full()
                        .flex_none()
                        .ml(sizes::px(RAIL_TEXT_GAP))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font(digit_role.font())
                        .text_size(digit_role.size_px())
                        .text_color(col(digit_fg));
                    if let Some(digit) = &self.ext.digit {
                        digit_el = digit_el.child(digit.value.to_string());
                        if !digit.label.is_empty() {
                            let hint = digit.label.clone();
                            digit_el = digit_el.tooltip(move |_window, cx| {
                                AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette }))
                            });
                        }
                    }
                    rail = rail.child(digit_el);
                }

                // Маска: кнопка 32, глиф 19 своей отрисовкой; вырезы красятся
                // подложкой строки (в покое и под курсором — вторым слоем).
                {
                    let zone =
                        div().w(sizes::px(RAIL_ACTION_W)).flex_none().ml(sizes::px(RAIL_GAP)).flex().justify_center();
                    if let Some(mask) = &self.ext.mask {
                        // Действует зона только с обработчиком на включённой строке:
                        // без него — видимый глиф с подсказкой, но не кнопка в дереве
                        // (GPUI 0.3 не даёт aria-disabled; роль без действия диктор
                        // объявил бы рабочей кнопкой).
                        let mask_acts = enabled && mask.clickable() && self.ext.mask_handler.is_some();
                        let (rest_fg, hover_fg) = mask_colors(&palette, mask.kind, enabled);
                        let rest_cut = fill_rest.unwrap_or(if self.ext.variant == RowVariant::Grouped {
                            palette.card
                        } else {
                            palette.bg
                        });
                        let hover_cut = hover_fill_ext.unwrap_or(rest_cut);
                        let glyph = sizes::px(MASK_GLYPH);
                        let mut stack =
                            div().relative().w(glyph).h(glyph).child(mask_element(glyph, col(rest_fg), col(rest_cut)));
                        if mask_acts {
                            let group_name = gpui::SharedString::from(format!("row-zone-{}-mask", self.element_id()));
                            stack = stack.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .opacity(0.0)
                                    .group_hover(group_name.clone(), |style| style.opacity(1.0))
                                    .child(mask_element(glyph, col(hover_fg), col(hover_cut))),
                            );
                        }
                        let mut zone_el = div()
                            .id(ElementId::from(format!("{}-mask", self.element_id())))
                            .w(sizes::px(RAIL_ACTION_W))
                            .h(sizes::px(RAIL_ACTION_W))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(sizes::px(sizes::RADIUS_CONTROL))
                            .child(stack);
                        if mask_acts {
                            zone_el = zone_el.role(Role::Button).aria_label(mask.label.clone());
                            let group_name = gpui::SharedString::from(format!("row-zone-{}-mask", self.element_id()));
                            zone_el = zone_el.group(group_name);
                            zone_el = zone_el.hover(move |style| style.bg(col(palette.hover)));
                            if mask.kind == MaskKind::Active {
                                zone_el = zone_el.cursor_pointer();
                            }
                            let handler = self.ext.mask_handler.clone().expect("mask_acts требует обработчика");
                            let on_activate = Rc::clone(&handler);
                            zone_el = zone_el
                                .on_mouse_up(MouseButton::Left, move |_event: &MouseUpEvent, window, cx| {
                                    cx.stop_propagation();
                                    handler(window, cx);
                                })
                                .on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                                    on_activate(window, cx);
                                });
                        }
                        if !mask.tip.is_empty() {
                            let hint = mask.tip.clone();
                            zone_el = zone_el.tooltip(move |_window, cx| {
                                AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette }))
                            });
                        }
                        rail = rail.child(zone.child(zone_el));
                    } else {
                        rail = rail.child(zone);
                    }
                }

                // Шеврон: кнопка 28, глиф 16; состояние раскрытия — в дереве.
                {
                    let zone =
                        div().w(sizes::px(RAIL_EXPAND_W)).flex_none().ml(sizes::px(RAIL_GAP)).flex().justify_center();
                    if let Some(expand) = &self.ext.expand {
                        // Как у маски: без обработчика или на отключённой строке
                        // шеврон — только глиф, роли кнопки в дереве нет.
                        let expand_acts = enabled && self.ext.expand_handler.is_some();
                        let icon = chevron_icon(expand.expanded);
                        let glyph = sizes::px(CHEVRON_GLYPH);
                        let fg = if enabled { palette.weak } else { palette.faint };
                        let mut stack = div().relative().w(glyph).h(glyph).child(icon.element(glyph, col(fg)));
                        if expand_acts {
                            let group_name = gpui::SharedString::from(format!("row-zone-{}-expand", self.element_id()));
                            stack = stack.child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .opacity(0.0)
                                    .group_hover(group_name.clone(), |style| style.opacity(1.0))
                                    .child(icon.element(glyph, col(palette.text))),
                            );
                        }
                        let mut zone_el = div()
                            .id(ElementId::from(format!("{}-expand", self.element_id())))
                            .w(sizes::px(RAIL_EXPAND_W))
                            .h(sizes::px(RAIL_EXPAND_W))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(sizes::px(sizes::RADIUS_CONTROL))
                            .child(stack);
                        if expand_acts {
                            // Состояние — `aria_expanded`, не selected: с selected
                            // на Windows GPUI 0.3 не отдаёт ни Invoke, ни Toggle
                            // (accesskit исключает invocable при выбранности),
                            // а с expanded диктор получает ExpandCollapsePattern.
                            zone_el = zone_el
                                .role(Role::Button)
                                .aria_label(expand.label.clone())
                                .aria_expanded(expand.expanded);
                            let group_name = gpui::SharedString::from(format!("row-zone-{}-expand", self.element_id()));
                            zone_el = zone_el
                                .group(group_name)
                                .cursor_pointer()
                                .hover(move |style| style.bg(col(palette.hover)));
                            let handler = self.ext.expand_handler.clone().expect("expand_acts требует обработчика");
                            let on_click = Rc::clone(&handler);
                            let on_expand = Rc::clone(&handler);
                            let on_collapse = Rc::clone(&handler);
                            zone_el = zone_el
                                .on_mouse_up(MouseButton::Left, move |_event: &MouseUpEvent, window, cx| {
                                    cx.stop_propagation();
                                    handler(window, cx);
                                })
                                .on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                                    on_click(window, cx);
                                })
                                .on_a11y_action(AccessibleAction::Expand, move |_data, window, cx| {
                                    on_expand(window, cx);
                                })
                                .on_a11y_action(AccessibleAction::Collapse, move |_data, window, cx| {
                                    on_collapse(window, cx);
                                });
                        }
                        if !expand.label.is_empty() {
                            let hint = expand.label.clone();
                            zone_el = zone_el.tooltip(move |_window, cx| {
                                AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette }))
                            });
                        }
                        rail = rail.child(zone.child(zone_el));
                    } else {
                        rail = rail.child(zone);
                    }
                }

                content = content.child(rail);
            }
        } else {
            content = content.child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .font(label_role.font())
                    .text_size(label_role.size_px())
                    .text_color(col(base.label_fg))
                    .child(self.label.clone()),
            );
            if let Some(secondary) = self.secondary.as_ref().filter(|text| !text.is_empty()) {
                content = content.child(
                    div()
                        .flex_none()
                        .min_w(sizes::px(0.0))
                        .truncate()
                        .font(NOTE.font())
                        .text_size(NOTE.size_px())
                        .text_color(col(base.secondary_fg))
                        .child(secondary.clone()),
                );
            }
        }

        element = element
            .w_full()
            .h(sizes::px(height))
            .flex()
            .flex_row()
            .items_center()
            .rounded(sizes::px(corner))
            .border_1()
            .border_color(col(if ext_active { TRANSPARENT } else { stroke_rest.unwrap_or(TRANSPARENT) }));
        if ext_active {
            // Заливка и кромка — отдельным inset-слоем, как `rect.shrink(inset)`
            // в egui: сама строка остаётся полным rect, поэтому полоска от края
            // строки (`stripe_offset`), текст от 12 и рельс от правого края
            // строки сходятся с эталоном и с `rail_offsets()` без поправки на
            // inset. Hover красит слой через группу строки, рамка фокуса —
            // элемент целиком (visually — поверх слоя).
            element = element.relative();
            let surface_group = SharedString::from(format!("row-surface-{}", self.element_id()));
            if enabled {
                element = element.group(surface_group.clone());
            }
            let mut layer = div()
                .absolute()
                .left(sizes::px(inset))
                .right(sizes::px(inset))
                .top(sizes::px(inset))
                .bottom(sizes::px(inset))
                .rounded(sizes::px(corner))
                .border_1()
                .border_color(col(stroke_rest.unwrap_or(TRANSPARENT)));
            if let Some(fill) = fill_rest {
                layer = layer.bg(col(fill));
            }
            if enabled && let Some(hover_fill) = hover_fill_ext {
                layer = layer.group_hover(surface_group.clone(), move |style| style.bg(col(hover_fill)));
            }
            element = element.child(layer);
            // Полоска выбранной — поверх левого поля, как в egui-rows_ext:
            // центр со смещением варианта от края строки (1.5 у кромки, 4 у групповых).
            if selected {
                let bar_top = ((height - base.bar_h) / 2.0).max(0.0);
                element = element.child(
                    div()
                        .absolute()
                        .left(sizes::px(surface.stripe_offset - BAR_W / 2.0))
                        .top(sizes::px(bar_top))
                        .w(sizes::px(BAR_W))
                        .h(sizes::px(base.bar_h))
                        .rounded(sizes::px(BAR_RADIUS))
                        .bg(col(palette.accent)),
                );
            }
        } else {
            // Полоска выбранной строки вплотную к левому краю, как в `anvil-ui`;
            // у невыбранной место пусто и прозрачно — текст на одной вертикали.
            element = element.child(
                div()
                    .flex_none()
                    .w(sizes::px(BAR_W))
                    .h(sizes::px(base.bar_h))
                    .rounded(sizes::px(BAR_RADIUS))
                    .bg(col(base.bar.unwrap_or(TRANSPARENT))),
            );
        }
        element = element.child(content);

        if !ext_active && let Some(fill) = fill_rest {
            element = element.bg(col(fill));
        }

        if enabled {
            if ext_active {
                // Подложку под курсором красит inset-слой выше; элемент только
                // курсор и рамка фокуса.
                element = element
                    .cursor_pointer()
                    .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
            } else {
                let hover_fill = match &self.kind {
                    RowKind::List => resolve(&palette, selected, true, State::Hover).fill,
                    RowKind::Nav { tone, trailing } => {
                        resolve_nav(&palette, selected, true, State::Hover, *tone, trailing.as_ref().map(|(_, t)| *t))
                            .fill
                    }
                };
                element = element
                    .cursor_pointer()
                    .hover(move |style| match hover_fill {
                        // У выбранной заливка та же, что в покое, — hover её не трогает.
                        Some(fill) => style.bg(col(fill)),
                        None => style,
                    })
                    .focus_visible(move |style| style.border_2().border_color(col(palette.accent_text)));
            }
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

        if let Some(hint) = self.tooltip_text() {
            element = element
                .tooltip(move |_window, cx| AnyView::from(cx.new(|_cx| HintView { text: hint.clone(), palette })));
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

    #[test]
    fn geometry_matches_anvil_ui_list_row() {
        // `docs/STYLE.md` §9a и §4: высота 44, радиус строки списка 6,
        // полоска выбранной 3 × 28 со скруглением 2.
        assert_eq!(sizes::LIST_ROW_H, 44.0);
        assert_eq!(sizes::RADIUS_CONTROL, 6.0);
        assert_eq!(BAR_W, 3.0);
        assert_eq!(BAR_H, 28.0);
        assert_eq!(BAR_RADIUS, 2.0);
        assert_eq!(row_height(None), sizes::LIST_ROW_H);
        // Строка профиля и шага в `anvil-ui` — 52 (`docs/STYLE.md` §9a).
        assert_eq!(row_height(Some(52.0)), 52.0);
    }

    #[test]
    fn normal_and_hover_follow_the_kit() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());

            let plain = resolve(&p, false, true, State::Normal);
            assert_eq!(plain.fill, None, "обычная строка прозрачна: лежит на фоне родителя");
            assert_eq!(plain.bar, None);
            assert_eq!(plain.label_fg, p.text);
            assert_eq!(plain.secondary_fg, p.weak, "вторичный текст — пояснение weak");
            assert!(!plain.semibold);

            let hovered = resolve(&p, false, true, State::Hover);
            assert_eq!(hovered.fill, Some(p.hover));
            assert_eq!(hovered.label_fg, p.text);
            assert_eq!(hovered.secondary_fg, p.weak);

            let selected = resolve(&p, true, true, State::Normal);
            assert_eq!(selected.fill, Some(p.raised), "выбранная — raised (§9a)");
            assert_eq!(selected.bar, Some(p.accent), "полоска акцента слева (§9a)");
            assert_eq!(selected.label_fg, p.text, "цветного текста на raised нет");
            assert_eq!(selected.secondary_fg, p.weak);
            assert!(selected.semibold, "выбранный пункт — полужирным (шкала текста)");

            // Под курсором выбранная не меняется: состояние уже показано.
            assert_eq!(resolve(&p, true, true, State::Hover), selected);
        }
    }

    #[test]
    fn disabled_keeps_selection_but_flattens_text() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            for state in [State::Normal, State::Hover] {
                let plain = resolve(&p, false, false, state);
                assert_eq!(plain.fill, None);
                assert_eq!(plain.bar, None);
                assert_eq!(plain.label_fg, p.faint);
                assert_eq!(plain.secondary_fg, p.faint);
                assert!(!plain.semibold);

                let selected = resolve(&p, true, false, state);
                assert_eq!(selected.fill, Some(p.raised), "состояние видно и у недоступной");
                assert_eq!(selected.bar, Some(p.accent));
                assert_eq!(selected.label_fg, p.faint, "текст плоский, как у недоступной кнопки");
                assert_eq!(selected.secondary_fg, p.faint);
                assert!(!selected.semibold);
            }
        }
    }

    /// Вторичный текст и подпись держат контраст на своей подложке во всех
    /// акцентах и темах. Отключённая строка сюда не входит: `faint` — цвет
    /// недоступного, ему контраст не положен (`docs/STYLE.md` §2.1).
    #[test]
    fn enabled_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                // Фон родителя под прозрачной обычной строкой: то, на чём
                // список может лежать (как `resting` у кнопок).
                for under in [p.bg, p.card, p.surface] {
                    let plain = resolve(&p, false, true, State::Normal);
                    assert!(contrast(plain.label_fg, under) >= 4.5, "подпись на фоне родителя / {}", accent.name);
                    assert!(contrast(plain.secondary_fg, under) >= 4.5, "вторичный на фоне родителя / {}", accent.name);
                }
                for (selected, state) in [(true, State::Normal), (false, State::Hover)] {
                    let style = resolve(&p, selected, true, state);
                    let fill = style.fill.expect("у выбранной и под курсором подложка есть");
                    let ratio = contrast(style.label_fg, fill);
                    assert!(ratio >= 4.5, "подпись на подложке / {}: {ratio:.2}:1", accent.name);
                    let ratio = contrast(style.secondary_fg, fill);
                    assert!(ratio >= 4.5, "вторичный на подложке / {}: {ratio:.2}:1", accent.name);
                }
            }
        }
    }

    #[test]
    fn activation_needs_enabled_and_handler_on_every_channel() {
        assert!(fires(true, true));
        assert!(!fires(false, true), "отключённая не слушает ни мышь, ни клавиши, ни Select");
        assert!(!fires(true, false), "без обработчика каналы не вешаются");
        assert!(!fires(false, false));
    }

    #[test]
    fn constructor_defaults_label_to_name_and_never_derives_name() {
        let p = Palette::new(false, Accent::default());
        let row = ListRow::new(p, "project-row", "Alpha");
        assert_eq!(&*row.accessible_name(), "Alpha");
        assert_eq!(row.element_id(), ElementId::from("project-row"));
        assert_eq!(&*row.label, "Alpha", "подпись по умолчанию — то же имя");
        assert_eq!(row.secondary, None);
        assert!(!row.selected && !row.disabled);

        let named =
            ListRow::new(p, "project-row", "Alpha, работает").label("Alpha").secondary("работает").selected(true);
        assert_eq!(&*named.accessible_name(), "Alpha, работает", "имя не выводится из подписи и вторичного текста");
        assert_eq!(&*named.label, "Alpha");
        assert_eq!(named.secondary.as_deref(), Some("работает"));
        assert!(named.selected);
    }

    #[test]
    fn list_rows_get_stable_distinct_ids() {
        let p = Palette::new(false, Accent::default());
        // Две строки одного списка: префикс общий, индекс разный — id разные,
        // а перестройка той же строки даёт тот же id (фокус и состояние не прыгают).
        let first = ListRow::at(p, ElementId::named_usize("project-row", 0), "Alpha");
        let second = ListRow::at(p, ElementId::named_usize("project-row", 1), "Beta");
        let rebuilt = ListRow::at(p, ElementId::named_usize("project-row", 0), "Alpha");
        assert_ne!(first.element_id(), second.element_id());
        assert_eq!(first.element_id(), rebuilt.element_id());
        assert_eq!(first.element_id(), ElementId::from(("project-row", 0usize)));

        // Ключ-строка вместо индекса — тоже стабильный и различный.
        let by_key = ListRow::at(p, ElementId::from(format!("project-{}", "beta")), "Beta");
        assert_ne!(by_key.element_id(), first.element_id());
    }

    #[test]
    fn owned_name_and_secondary_need_no_leak() {
        let p = Palette::new(false, Accent::default());
        // Имя и вторичный текст собраны в format! и исходные строки уронены
        // до любых проверок: строка держит владеющие копии, утечка не нужна.
        let row = {
            let dynamic_name = format!("Проект {}, собирается", 7);
            let dynamic_secondary = format!("сборка {}", "2353af9");
            ListRow::at(p, ElementId::named_usize("project-row", 7), dynamic_name).secondary(dynamic_secondary)
        };
        assert_eq!(&*row.accessible_name(), "Проект 7, собирается");
        assert_eq!(row.secondary.as_deref(), Some("сборка 2353af9"));
    }

    #[test]
    fn tooltip_defaults_to_full_row_text() {
        let p = Palette::new(false, Accent::default());
        let plain = ListRow::new(p, "r", "Alpha");
        assert_eq!(plain.tooltip_text().as_deref(), Some("Alpha"));

        let with_secondary = ListRow::new(p, "r", "Alpha, работает").label("Alpha").secondary("работает");
        assert_eq!(
            with_secondary.tooltip_text().as_deref(),
            Some("Alpha · работает"),
            "длинная строка обрезается на экране, целиком — в подсказке"
        );

        // Пустой вторичный текст — как отсутствие: в подсказку разделитель не идёт.
        let empty_secondary = ListRow::new(p, "r", "Alpha").secondary("");
        assert_eq!(empty_secondary.secondary, None);
        assert_eq!(empty_secondary.tooltip_text().as_deref(), Some("Alpha"));

        // Явная подсказка старше собранной; пустая — подсказки нет вовсе.
        let hinted = with_secondary.tooltip("Полный текст строки");
        assert_eq!(hinted.tooltip_text().as_deref(), Some("Полный текст строки"));
        let unhinted = ListRow::new(p, "r", "Alpha").tooltip("");
        assert_eq!(unhinted.tooltip_text(), None);
    }

    #[test]
    fn nav_geometry_matches_anvil_ui_nav_item() {
        // `nav_item` в egui: высота 34 (§4.2 «строка навигации»), бар 3 × (h−16)
        // со скруглением 2, точка r=4 с центром в 16 от края, подпись в 30,
        // пилюля 18 высотой (текст + 12 по ширине, радиус — половина высоты).
        assert_eq!(sizes::NAV_BAR_H, 34.0);
        assert_eq!(sizes::NAV_ROW_H, 40.0, "строка-переход nav_rows — 40 (§4.2)");
        assert_eq!(BAR_W, 3.0);
        assert_eq!(NAV_BAR_H, sizes::NAV_BAR_H - 16.0);
        assert_eq!(BAR_RADIUS, 2.0);
        assert_eq!(NAV_DOT_CENTER_X, 16.0);
        assert_eq!(NAV_DOT_RADIUS, 4.0);
        assert_eq!(NAV_TEXT_X, 30.0);
        assert_eq!(NAV_PILL_H, 18.0);
        // Раскладка сходится арифметикой констант: полоса 3, поле до коробки
        // точки, центр коробки — 16, подпись после коробки и зазора 9 — 30.
        let pad_before_dot = NAV_DOT_CENTER_X - NAV_DOT_BOX / 2.0 - BAR_W;
        assert_eq!(BAR_W + pad_before_dot + NAV_DOT_BOX / 2.0, NAV_DOT_CENTER_X);
        assert_eq!(
            BAR_W + pad_before_dot + NAV_DOT_BOX + (NAV_TEXT_X - NAV_DOT_CENTER_X - NAV_DOT_BOX / 2.0),
            NAV_TEXT_X
        );
    }

    #[test]
    fn nav_tone_colors_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            assert_eq!(tone_color(&p, Tone::Neutral), p.weak);
            assert_eq!(tone_color(&p, Tone::Accent), p.accent_text);
            assert_eq!(tone_color(&p, Tone::Success), p.success);
            assert_eq!(tone_color(&p, Tone::Warning), p.warning);
            assert_eq!(tone_color(&p, Tone::Danger), p.danger);
        }
    }

    #[test]
    fn nav_styles_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                let plain = resolve_nav(&p, false, true, State::Normal, tone, Some(Tone::Accent));
                assert_eq!(plain.fill, None, "обычный пункт прозрачен / {tone:?}");
                assert_eq!(plain.bar, None);
                assert_eq!(plain.bar_h, NAV_BAR_H);
                assert_eq!(plain.label_fg, p.text);
                assert!(!plain.semibold);
                assert_eq!(plain.dot, Some(tone_color(&p, tone)), "точка — тоном / {tone:?}");
                assert_eq!(plain.trailing, Some((p.accent_text, p.badge_fill(p.accent_text))));

                let hovered = resolve_nav(&p, false, true, State::Hover, tone, None);
                assert_eq!(hovered.fill, Some(p.hover));

                let selected = resolve_nav(&p, true, true, State::Normal, tone, Some(Tone::Success));
                assert_eq!(selected.fill, Some(p.soft(p.accent)), "выбранный — мягкий акцент, не raised");
                assert_eq!(selected.bar, Some(p.accent));
                assert_eq!(selected.bar_h, NAV_BAR_H, "полоска навигации 18, не 28 как у строки списка");
                assert!(selected.semibold, "выбранный пункт полужирным");
                assert_eq!(selected.dot, Some(tone_color(&p, tone)));
                assert_eq!(selected.trailing, Some((p.success, p.badge_fill(p.success))));
                assert_eq!(resolve_nav(&p, true, true, State::Hover, tone, Some(Tone::Success)), selected);

                // Отключённый: подложка и полоска выбранного остаются, всё плоское.
                let off = resolve_nav(&p, true, false, State::Normal, tone, Some(Tone::Accent));
                assert_eq!(off.fill, Some(p.soft(p.accent)));
                assert_eq!(off.bar, Some(p.accent));
                assert_eq!(off.label_fg, p.faint);
                assert_eq!(off.dot, Some(p.faint));
                assert_eq!(off.trailing, Some((p.faint, p.badge_fill(p.faint))));
                assert!(!off.semibold);
                let off_plain = resolve_nav(&p, false, false, State::Hover, tone, None);
                assert_eq!(off_plain.fill, None);
                assert_eq!(off_plain.bar, None);
            }
        }
    }

    /// Подпись выбранного пункта (`text`) на полупрозрачном `soft(accent)`
    /// поверх фона панели, и текст пилюли на своей непрозрачной подложке.
    #[test]
    fn nav_enabled_text_reads_on_its_fill() {
        fn over(fg: Rgba, under: Rgba) -> Rgba {
            let blend = |f: f32, u: f32| f * fg.a + u * (1.0 - fg.a);
            Rgba { r: blend(fg.r, under.r), g: blend(fg.g, under.g), b: blend(fg.b, under.b), a: 1.0 }
        }
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                let selected = resolve_nav(&p, true, true, State::Normal, Tone::Neutral, None);
                for under in [p.bg, p.card, p.surface] {
                    let fill = over(selected.fill.expect("у выбранного подложка есть"), under);
                    assert!(
                        contrast(selected.label_fg, fill) >= 4.5,
                        "подпись выбранного на soft(accent) / {} dark={dark}",
                        accent.name
                    );
                }
                for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                    let style = resolve_nav(&p, false, true, State::Normal, Tone::Neutral, Some(tone));
                    let (fg, fill) = style.trailing.expect("пилюля задана");
                    assert!(contrast(fg, fill) >= 4.5, "пилюля {tone:?} / {} dark={dark}", accent.name);
                }
            }
        }
    }

    #[test]
    fn nav_item_defaults_label_to_name_and_keeps_tone_and_trailing() {
        let p = Palette::new(false, Accent::default());
        let item = NavItem::new(p, "side-project", "Alpha", Tone::Success);
        assert_eq!(&*item.row.accessible_name(), "Alpha");
        assert_eq!(item.row.element_id(), ElementId::from("side-project"));
        assert_eq!(&*item.row.label, "Alpha", "подпись по умолчанию — то же имя");
        assert_eq!(item.row.height, Some(sizes::NAV_BAR_H), "высота пункта фиксирована навигацией");
        match &item.row.kind {
            RowKind::Nav { tone, trailing } => {
                assert_eq!(*tone, Tone::Success);
                assert_eq!(*trailing, None);
            }
            RowKind::List => panic!("пункт навигации не должен быть обычной строкой"),
        }

        let rich = NavItem::new(p, "side-project", "Alpha, 3 обновления", Tone::Success)
            .label("Alpha")
            .trailing("3", Tone::Accent)
            .selected(true);
        assert_eq!(&*rich.row.accessible_name(), "Alpha, 3 обновления", "имя не выводится из подписи");
        match &rich.row.kind {
            RowKind::Nav { trailing, .. } => {
                assert_eq!(trailing.as_ref().map(|(t, tone)| (&**t, *tone)), Some(("3", Tone::Accent)));
            }
            RowKind::List => panic!("пункт навигации не должен быть обычной строкой"),
        }
        assert!(rich.row.selected && !rich.row.disabled);

        // Пустая завершающая пилюля — как отсутствие.
        let bare = NavItem::new(p, "side-project", "Alpha", Tone::Neutral).trailing("", Tone::Danger);
        match &bare.row.kind {
            RowKind::Nav { trailing, .. } => assert_eq!(*trailing, None),
            RowKind::List => panic!("пункт навигации не должен быть обычной строкой"),
        }
    }

    #[test]
    fn nav_row_ids_are_stable_and_distinct() {
        let first = nav_row_id("pages", 0);
        let second = nav_row_id("pages", 1);
        let rebuilt = nav_row_id("pages", 0);
        assert_ne!(first, second);
        assert_eq!(first, rebuilt, "перестройка той же строки даёт тот же id");
        assert_eq!(first, ElementId::named_usize("pages", 0));

        // Имена групп hover-слоёв выводятся из id и у разных строк разные.
        assert_ne!(nav_icon_group_name(&first), nav_icon_group_name(&second));
        assert!(nav_icon_group_name(&first).starts_with("nav-row-"));
    }

    #[test]
    fn nav_row_option_defaults_label_to_name_and_keeps_value() {
        let row = NavRowOption::new("Профили").value("3");
        assert_eq!(&*row.label, "Профили", "подпись по умолчанию — то же имя");
        assert_eq!(&*row.name, "Профили");
        assert_eq!(&*row.value, "3");
        assert_eq!(row.icon, None);
        assert!(!row.disabled);

        let relabeled = NavRowOption::new("Профили, 3 профиля").label("Профили").value("3").disabled(true);
        assert_eq!(&*relabeled.name, "Профили, 3 профиля", "имя не выводится из подписи и значения");
        assert_eq!(&*relabeled.label, "Профили");
        assert!(relabeled.disabled);
    }

    #[test]
    fn nav_rows_icons_must_be_all_or_none() {
        let all = [NavRowOption::new("А").icon(Icon::Keyboard), NavRowOption::new("Б").icon(Icon::Layers)];
        let none = [NavRowOption::new("А"), NavRowOption::new("Б")];
        let mixed = [NavRowOption::new("А").icon(Icon::Keyboard), NavRowOption::new("Б")];
        assert!(nav_icons_homogeneous(&all));
        assert!(nav_icons_homogeneous(&none));
        assert!(!nav_icons_homogeneous(&mixed), "значки — у всех строк или ни у одной");
        assert!(nav_icons_homogeneous(&[]));
    }

    #[test]
    fn nav_arrow_keys_are_vertical_only() {
        assert_eq!(nav_key_direction("down"), Some(NavDirection::Next));
        assert_eq!(nav_key_direction("arrowdown"), Some(NavDirection::Next));
        assert_eq!(nav_key_direction("up"), Some(NavDirection::Prev));
        assert_eq!(nav_key_direction("arrowup"), Some(NavDirection::Prev));
        assert_eq!(nav_key_direction("home"), Some(NavDirection::First));
        assert_eq!(nav_key_direction("end"), Some(NavDirection::Last));
        // Горизонталь вертикальному блоку не принадлежит, Enter/Space — клик GPUI.
        assert_eq!(nav_key_direction("left"), None);
        assert_eq!(nav_key_direction("right"), None);
        assert_eq!(nav_key_direction("enter"), None);
        assert_eq!(nav_key_direction("space"), None);
        assert_eq!(nav_key_direction("tab"), None);
    }

    #[test]
    fn nav_arrows_wrap_and_skip_disabled() {
        // Строки: включён, отключён, включён, отключён.
        let flags = [false, true, false, true];
        assert_eq!(nav_arrow_target(&flags, 0, NavDirection::Next), Some(2), "↓ пропускает отключённую");
        assert_eq!(nav_arrow_target(&flags, 2, NavDirection::Next), Some(0), "↓ по кругу");
        assert_eq!(nav_arrow_target(&flags, 0, NavDirection::Prev), Some(2), "↑ по кругу назад");
        assert_eq!(nav_arrow_target(&flags, 2, NavDirection::Prev), Some(0));
        assert_eq!(nav_arrow_target(&flags, 1, NavDirection::Next), Some(2), "от отключённой — к следующей включённой");
        assert_eq!(nav_arrow_target(&flags, 1, NavDirection::Prev), Some(0));
        assert_eq!(nav_arrow_target(&flags, 2, NavDirection::First), Some(0), "Home — первый включённый");
        assert_eq!(nav_arrow_target(&flags, 0, NavDirection::Last), Some(2), "End — последний включённый");
    }

    #[test]
    fn nav_arrows_have_nowhere_to_go_without_enabled() {
        assert_eq!(nav_arrow_target(&[], 0, NavDirection::Next), None);
        assert_eq!(nav_arrow_target(&[true, true], 0, NavDirection::Next), None, "все отключены");
        assert_eq!(nav_arrow_target(&[true], 0, NavDirection::First), None);
        // Один включённый: цель — он сам (фокус остаётся, активации нет).
        assert_eq!(nav_arrow_target(&[false, true], 0, NavDirection::Next), Some(0));
        assert_eq!(nav_arrow_target(&[false, true], 5, NavDirection::Next), Some(0));
        assert_eq!(nav_arrow_target(&[false, true], 5, NavDirection::Prev), Some(0));
    }

    #[test]
    fn nav_row_tooltip_defaults_to_full_row_text() {
        let plain = NavRowOption::new("Горячие клавиши");
        assert_eq!(plain.tooltip_text().as_deref(), Some("Горячие клавиши"));

        let with_value = NavRowOption::new("Профили, 3 профиля").label("Профили").value("3");
        assert_eq!(
            with_value.tooltip_text().as_deref(),
            Some("Профили · 3"),
            "длинная строка обрезается на экране, целиком — в подсказке"
        );

        let hinted = with_value.clone().tooltip("Полный текст строки");
        assert_eq!(hinted.tooltip_text().as_deref(), Some("Полный текст строки"));
        let unhinted = with_value.tooltip("");
        assert_eq!(unhinted.tooltip_text(), None);
    }

    // ─── Расширение rows_ext: по умолчанию выключено, билдеры и высоты ───

    #[test]
    fn ext_is_off_by_default() {
        let p = Palette::new(false, Accent::default());
        let row = ListRow::at(p, ElementId::named_usize("r", 0), "Alpha, работает").secondary("работает");
        assert!(!row.ext.active(), "без вызовов расширения строка идёт прежним путём");
        assert!(!row.ext.rail_present());
        assert!(!row.ext.has_detail());
        assert_eq!(row.ext.variant, RowVariant::Plain);
        assert_eq!(row.resolved_height(), sizes::LIST_ROW_H);
    }

    #[test]
    fn ext_density_and_detail_drive_height_unless_explicit() {
        let p = Palette::new(false, Accent::default());
        // Вторая строка без плотности — компактная высота 52.
        let detailed = ListRow::at(p, ElementId::named_usize("r", 0), "Aurora").detail("Запущен", Tone::Success);
        assert!(detailed.ext.active());
        assert_eq!(detailed.resolved_height(), 52.0);

        // Плотность крупно — 80, слот 44/38, имя 18 semibold.
        let large = ListRow::at(p, ElementId::named_usize("r", 1), "Aurora")
            .density(RowDensity::LARGE)
            .detail("Запущен", Tone::Success);
        assert_eq!(large.resolved_height(), 80.0);
        assert_eq!(large.ext.icon_slot, 44.0);
        assert_eq!(large.ext.icon_box, 38.0);
        assert_eq!(large.ext.name_size, Some(18.0));
        assert!(large.ext.name_semibold);

        // Явная высота старше плотности в любом порядке вызовов.
        let explicit_first =
            ListRow::at(p, ElementId::named_usize("r", 2), "Aurora").height(64.0).density(RowDensity::LARGE);
        assert_eq!(explicit_first.resolved_height(), 64.0);
        let explicit_last =
            ListRow::at(p, ElementId::named_usize("r", 3), "Aurora").density(RowDensity::LARGE).height(64.0);
        assert_eq!(explicit_last.resolved_height(), 64.0);
    }

    #[test]
    fn ext_builders_keep_values_and_empty_means_absent() {
        let p = Palette::new(false, Accent::default());
        let row = ListRow::at(p, ElementId::named_usize("r", 0), "Aurora, 2, Запущен")
            .label("Aurora")
            .variant(RowVariant::Card)
            .detail("Запущен", Tone::Success)
            .detail("", Tone::Danger)
            .detail("3 профиля", Tone::Neutral)
            .detail_mono("88 мс")
            .digit(2, "Клавиша 2 — Aurora")
            .mask(MaskSpec::new(MaskKind::Active, "Открыть приватно в Aurora"))
            .expand(false, "Профили Aurora");
        assert_eq!(row.ext.variant, RowVariant::Card);
        assert_eq!(row.ext.detail.len(), 2, "пустой статус пропущен");
        assert_eq!(row.ext.detail[0].1, Tone::Success);
        assert_eq!(row.ext.detail_mono.as_deref(), Some("88 мс"));
        assert_eq!(row.ext.digit.as_ref().map(|d| d.value), Some(2));
        assert!(row.ext.rail_present());
        assert!(row.ext.has_detail());

        // Имя для диктора конструктора при этом не тронуто (правило набора).
        assert_eq!(&*row.accessible_name(), "Aurora, 2, Запущен");

        let mono_off = ListRow::at(p, ElementId::named_usize("r", 1), "Aurora").detail_mono("");
        assert_eq!(mono_off.ext.detail_mono, None);
        assert!(!mono_off.ext.has_detail());
    }

    #[test]
    fn ext_tooltip_includes_second_line_in_full() {
        let p = Palette::new(false, Accent::default());
        let row = ListRow::at(p, ElementId::named_usize("r", 0), "Aurora, 2, Запущен, 88 мс")
            .label("Aurora")
            .detail("Запущен", Tone::Success)
            .detail_mono("88 мс");
        assert_eq!(row.tooltip_text().as_deref(), Some("Aurora · Запущен · 88 мс"));
    }

    #[test]
    fn ext_rail_reserves_all_slots_when_any_zone_present() {
        // Рельс собирается по любой одной зоне, а места держит все три.
        let p = Palette::new(false, Accent::default());
        let only_digit = ListRow::at(p, ElementId::named_usize("r", 0), "Aurora").digit(1, "Клавиша 1 — Aurora");
        assert!(only_digit.ext.rail_present());
        let only_mask =
            ListRow::at(p, ElementId::named_usize("r", 1), "Aurora").mask(MaskSpec::new(MaskKind::Dimmed, "x"));
        assert!(only_mask.ext.rail_present());
        let only_expand = ListRow::at(p, ElementId::named_usize("r", 2), "Aurora").expand(true, "Профили");
        assert!(only_expand.ext.rail_present());
        // rail_total_w сверяется с арифметикой render: резерв 14 в padding
        // контейнера плюс зоны и зазоры в потоке.
        assert_eq!(
            crate::rows_ext::rail_total_w(),
            RAIL_RIGHT_RESERVE + RAIL_EXPAND_W + RAIL_GAP + RAIL_ACTION_W + RAIL_GAP + RAIL_DIGIT_W + RAIL_TEXT_GAP
        );
    }
}
