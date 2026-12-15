//! Закреплённая панель справки «Все клавиши»: накладная панель списка
//! сочетаний у правого нижнего края поверх затемнения — аналог
//! `help_panel`/`help_layout` в `anvil-ui`
//! (`crates/anvil-ui/src/hints_ext.rs`, ветка `kit/integration`), собранная из
//! примитивов GPUI-набора: спокойная всплывающая поверхность с тенью
//! ([`Palette::popup`]/[`Palette::popup_shadow`], как у [`crate::dialog`]),
//! строки списка высотой 22 с ролью и именем, как у [`crate::rows::ListRow`],
//! чипы клавиш [`crate::kbd::Kbd`] — в общей колонке, рамка фокуса 2 px
//! `accent_text`, прокручиваемая колонка на [`gpui::ScrollHandle`].
//!
//! Числа и цвета — те же, что в egui-образце: поля панели 12, шапка 24,
//! зазоры 8 / 4, строка списка 22 через зазор 2, примечание 16, ширина
//! панели 300 (на узком месте — пол 220 или ширина места минус 28), отступы
//! панели от правого края 14 и над зарезервированной зоной 12, затемнение —
//! чёрный 120/255 в тёмной теме и 50/255 в светлой. Шапка с крестиком и
//! примечание закреплены, прокручивается только список: высота панели —
//! [`help_layout`] (не выше места над зарезервированной зоной; пол панели
//! 96, чтобы шапка оставалась в окне на минимальной высоте).
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): заголовок, имя и
//! подсказка крестика, примечание и имя каждого пункта — обязательные
//! аргументы; панель — роль `Dialog` с именем заголовка, крестик — `Button`,
//! пункты — `ListItem` с `aria_label` (полный текст «клавиши: описание»
//! составляет вызывающий в имени пункта). Ручки фокуса: индекс 0 — крестик,
//! `1..=items.len()` — пункты по порядку (как `help_focus_id` там); фокус
//! внутри панели ведут стрелки/Home/End/PageUp/PageDown ([`help_move`]),
//! список прокручивается к сфокусированному пункту ручкой прокрутки,
//! Esc закрывает — обработчики стоят на самих пунктах и крестике, поэтому
//! ходят только когда фокус внутри панели. Открытым состоянием владеет
//! вызывающий: панель рисуется, пока он её показывает, закрытие сообщает
//! `.on_close(..)`. Родитель панели обязан быть `relative` и на весь экран —
//! панель и затемнение абсолютны.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod help;
//! pub use help::{HelpItem, HelpPanel, help_layout, help_move, help_panel_width};
//!
//! // в состоянии вида программы:
//! // show_help: bool = false
//! // help_scroll: ScrollHandle = ScrollHandle::new()
//! // help_handles: Vec<FocusHandle> = (0..=n).map(|_| tab_stop_handle(cx)).collect()
//!
//! // отрисовка — последним слоем корневого relative-контейнера, когда show_help:
//! HelpPanel::new(palette, "keys-help", tr(lang, "Клавиши"), tr(lang, "Закрыть помощь"),
//!         tr(lang, "Esc — закрыть помощь"), items)
//!     .content_width(window.viewport_size().width.into())
//!     .window_height(window.viewport_size().height.into())
//!     .reserved_bottom_h(44.0)
//!     .focus_handles(self.help_handles.clone())
//!     .scroll_handle(self.help_scroll.clone())
//!     .on_close(cx, |this, _w, cx| { this.show_help = false; cx.notify(); })
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, App, Context, ElementId, FocusHandle, KeyDownEvent, Rgba, Role, ScrollHandle, SharedString,
    TextRun, Window, div,
};

use crate::a11y::focus_ring;
use crate::icons::Icon;
use crate::kbd::Kbd;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{NOTE, Role as TextRole};

/// Внутреннее поле панели, px.
pub const HELP_PAD: f32 = 12.0;
/// Высота закреплённой шапки панели (заголовок и крестик 24×24), px.
pub const HELP_HEADER_H: f32 = 24.0;
/// Зазор между шапкой и списком, px.
pub const HELP_GAP: f32 = 8.0;
/// Высота строки сочетания в списке, px.
pub const HELP_ROW_H: f32 = 22.0;
/// Зазор между строками списка, px.
pub const HELP_ROW_GAP: f32 = 2.0;
/// Зазор между списком и закреплённым примечанием внизу, px.
pub const HELP_NOTE_GAP: f32 = 4.0;
/// Высота закреплённого примечания внизу панели, px.
pub const HELP_NOTE_H: f32 = 16.0;
/// Ширина панели, px (на обычном месте).
pub const HELP_PANEL_W: f32 = 300.0;
/// Пол ширины панели на узком месте, px.
pub const HELP_PANEL_MIN_W: f32 = 220.0;
/// Отступ панели от краёв места: по бокам суммарно 28 (14 с каждого края
/// у вызывающего окна — панель стоит в 14 от правого края).
pub const HELP_PANEL_SIDE_MARGIN: f32 = 28.0;
/// Отступ панели от правого края окна, px.
pub const HELP_PANEL_RIGHT: f32 = 14.0;
/// Отступ панели над зарезервированной зоной снизу, px.
pub const HELP_PANEL_ABOVE: f32 = 12.0;
/// Пол высоты панели, px: на минимальном окне шапка остаётся в окне.
pub const HELP_PANEL_MIN_H: f32 = 96.0;
/// Отступ места панели от краёв окна при расчёте высоты, px (12 снизу и 8 сверху места).
const HELP_HEIGHT_MARGIN: f32 = 12.0 + 8.0;
/// Зазор между колонкой клавиш и описанием, px.
pub const HELP_KEYS_GAP: f32 = 8.0;
/// Зазор между чипами одного сочетания внутри колонки, px (как `item_spacing.x = 4` там).
pub const HELP_KEY_GAP: f32 = 4.0;
/// Размер значка крестика в шапке, px (как слот 14 там).
pub const HELP_CLOSE_ICON: f32 = 14.0;
/// Ширина чипа клавиши сверх её подписи, px (поля чипа, как в расчёте колонки там).
const KBD_PAD_X2: f32 = 10.0;
/// Текст клавиши в замере колонки и чипе: моноширинный 11.5, как `FontId::monospace(11.5)` там.
const KBD_TEXT: TextRole = TextRole::mono(11.5);

/// Цвет GPUI из канала палитры (как `col` в остальных компонентах набора).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Высота, которую занимают строки списка: `rows × 22 + (rows−1) × 2`
/// (пустой список — 0).
pub fn help_rows_height(rows: usize) -> f32 {
    if rows == 0 { 0.0 } else { rows as f32 * HELP_ROW_H + (rows - 1) as f32 * HELP_ROW_GAP }
}

/// Высота панели и оставшаяся высота прокручиваемого списка при высоте
/// окна `window_h` и числе строк `rows` — точная формула egui-образца:
/// панель не выше места над `reserved_bottom_h` (минус поля 12 и 8),
/// шапка и примечание фиксированы, прокручивается только список.
pub fn help_layout(window_h: f32, rows: usize, reserved_bottom_h: f32) -> (f32, f32) {
    let needed = HELP_PAD * 2.0 + HELP_HEADER_H + HELP_GAP + help_rows_height(rows) + HELP_NOTE_GAP + HELP_NOTE_H;
    let max_h = (window_h - reserved_bottom_h - HELP_HEIGHT_MARGIN).max(HELP_PANEL_MIN_H);
    let panel_h = needed.min(max_h);
    let list_h = (panel_h - HELP_PAD * 2.0 - HELP_HEADER_H - HELP_GAP - HELP_NOTE_GAP - HELP_NOTE_H).max(0.0);
    (panel_h, list_h)
}

/// Ширина панели на месте шириной `content_w`: 300, но не шире места минус 28
/// и не уже пола 220 (как `300.min((content.width() - 28).max(220))` там).
pub fn help_panel_width(content_w: f32) -> f32 {
    HELP_PANEL_W.min((content_w - HELP_PANEL_SIDE_MARGIN).max(HELP_PANEL_MIN_W))
}

/// Прозрачность затемнения под панелью: чёрный 120/255 в тёмной теме и
/// 50/255 в светлой (как `dim` в egui-образце).
fn backdrop_color(palette: &Palette) -> Rgba {
    let alpha = if palette.dark { 120.0 } else { 50.0 } / 255.0;
    Rgba { r: 0.0, g: 0.0, b: 0.0, a: alpha }
}

/// Куда ведёт клавиша фокус внутри панели (`0` — крестик, `1..=rows` —
/// пункты): ↓/→ — следующий, ↑/← — предыдущий, Home — крестик, End —
/// последний пункт, PageDown/PageUp — страница (число видимых строк,
/// не ниже 1). Ход упирается в края без круга: за пределами панели фокусу
/// делать нечего. Enter/Space — не сюда (их клик синтезирует GPUI на крестике).
pub fn help_move(focus: usize, rows: usize, key: &str, page: usize) -> usize {
    let max_focus = rows;
    let page = page.max(1);
    match key {
        "down" | "arrowdown" | "right" | "arrowright" => (focus + 1).min(max_focus),
        "up" | "arrowup" | "left" | "arrowleft" => focus.saturating_sub(1),
        "home" => 0,
        "end" => max_focus,
        "pagedown" | "page_down" | "prior" => (focus + page).min(max_focus),
        "pageup" | "page_up" | "next" => focus.saturating_sub(page),
        _ => focus,
    }
}

/// Сколько полных строк помещается в прокручиваемый список высотой `list_h`
/// (для PageUp/PageDown): строка 22 и зазор 2 между ними.
pub fn help_visible_rows(list_h: f32) -> usize {
    if list_h <= 0.0 { 1 } else { ((list_h + HELP_ROW_GAP) / (HELP_ROW_H + HELP_ROW_GAP)).floor().max(1.0) as usize }
}

/// Пункт списка по индексу фокуса панели: `None` — фокус на крестике (0) или
/// вне пунктов. Обратное соответствие `help_focus_id` egui-образца.
pub fn help_item_of_focus(focus: usize) -> Option<usize> {
    focus.checked_sub(1)
}

/// Ширина column клавиш одного сочетания по замеренным широтам подписей:
/// чип = подпись + 10, между чипами 4 (расчёт колонки egui-образца до букв).
fn combo_width(widths: &[f32]) -> f32 {
    let mut width = 0.0;
    for (index, text_w) in widths.iter().enumerate() {
        if index > 0 {
            width += HELP_KEY_GAP;
        }
        width += text_w + KBD_PAD_X2;
    }
    width
}

/// Один пункт списка «Все клавиши»: клавиши слева, описание справа, имя для
/// диктора — обязательный аргумент (обычно «Ctrl K: Открыть настройки»,
/// составляет вызывающий на своём языке; из клавиш и подписи не выводится).
#[derive(Debug, Clone, PartialEq)]
pub struct HelpItem {
    keys: Vec<SharedString>,
    label: SharedString,
    name: SharedString,
}

impl HelpItem {
    /// Пункт с именем `name` и подписью `label` для диктора и экрана; клавиши
    /// ставят `.keys(..)`. Пустое имя — ошибка в отладочной сборке.
    pub fn new(name: impl Into<SharedString>, label: impl Into<SharedString>) -> HelpItem {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "пункт справки без имени для диктора");
        HelpItem { keys: Vec::new(), label: label.into(), name }
    }

    /// Пункт с клавишами сразу: `&["Ctrl", "K"]` слева, подпись справа.
    pub fn with_keys(name: impl Into<SharedString>, label: impl Into<SharedString>, keys: &[&str]) -> HelpItem {
        HelpItem::new(name, label).keys(keys)
    }

    /// Подписи клавиш сочетания слева направо (чипы 11.5 моноширинные).
    pub fn keys(mut self, keys: &[&str]) -> HelpItem {
        self.keys = keys.iter().map(|key| SharedString::from(*key)).collect();
        self
    }
}

/// Единое ядро закрытия панели: крестик, щелчок по затемнению и Esc на
/// сфокусированном элементе панели идут сюда через [`fire_close`].
type HelpCore = Rc<dyn Fn(&mut Window, &mut App)>;

fn fire_close(core: &HelpCore, window: &mut Window, cx: &mut App) {
    core(window, cx);
}

/// Замеренная ширина подписи одной клавиши ролью чипа (GPUI кэширует лейауты строк).
fn key_text_width(window: &Window, text: &SharedString) -> f32 {
    let run = TextRun { len: text.len(), font: KBD_TEXT.font(), ..Default::default() };
    let line = window.text_system().shape_line(text.clone(), KBD_TEXT.size_px(), &[run], None);
    f32::from(line.width)
}

/// Панель справки «Все клавиши» (см. шапку модуля). Собирается конструктором
/// вида; обработчик закрытия — через `.on_close(..)` на вид вызывающего.
/// Без закрытия панель не снимется: клик по затемнению и крестик зовут
/// только обработчик, состояние показа хранит вызывающий.
#[derive(gpui::IntoElement)]
pub struct HelpPanel {
    palette: Palette,
    id: &'static str,
    title: SharedString,
    close_name: SharedString,
    note: SharedString,
    items: Vec<HelpItem>,
    content_width: f32,
    window_height: f32,
    reserved_bottom_h: f32,
    handles: Vec<FocusHandle>,
    scroll: Option<ScrollHandle>,
    core: Option<HelpCore>,
}

impl HelpPanel {
    /// Панель: палитра, стабильный `id`, заголовок, имя и подсказка крестика,
    /// закреплённое примечание и пункты — обязательны. Остальное — строителями:
    /// ширина места и высота окна (для [`help_layout`]), зарезервированная
    /// зона снизу, ручки фокуса, ручка прокрутки.
    pub fn new(
        palette: Palette,
        id: &'static str,
        title: impl Into<SharedString>,
        close_name: impl Into<SharedString>,
        note: impl Into<SharedString>,
        items: Vec<HelpItem>,
    ) -> HelpPanel {
        HelpPanel {
            palette,
            id,
            title: title.into(),
            close_name: close_name.into(),
            note: note.into(),
            items,
            content_width: 0.0,
            window_height: 0.0,
            reserved_bottom_h: 0.0,
            handles: Vec::new(),
            scroll: None,
            core: None,
        }
    }

    /// Ширина места панели (обычно ширина окна), px: по ней ширина панели.
    pub fn content_width(mut self, width: f32) -> HelpPanel {
        self.content_width = width.max(0.0);
        self
    }

    /// Высота окна, px: по ней высота панели и прокручиваемого списка.
    pub fn window_height(mut self, height: f32) -> HelpPanel {
        self.window_height = height.max(0.0);
        self
    }

    /// Высота, которую панель не занимает внизу окна (строка подсказок):
    /// панель кладётся над ней, а не перекрывает её.
    pub fn reserved_bottom_h(mut self, reserved: f32) -> HelpPanel {
        self.reserved_bottom_h = reserved.max(0.0);
        self
    }

    /// Ручки фокуса панели по порядку: индекс 0 — крестик, `1..=items.len()` —
    /// пункты по порядку ([`crate::a11y::tab_stop_handle`] из состояния вида,
    /// по одной на элемент). Без ручек панель рисуется, но фокус не получает.
    pub fn focus_handles(mut self, handles: Vec<FocusHandle>) -> HelpPanel {
        self.handles = handles;
        self
    }

    /// Ручка прокрутки списка (создаётся и хранится видом: `ScrollHandle::new()`
    /// один раз): ход фокуса стрелками прокручивает колонку к пункту.
    pub fn scroll_handle(mut self, scroll: ScrollHandle) -> HelpPanel {
        self.scroll = Some(scroll);
        self
    }

    /// Обработчик закрытия: зовётся ровно один раз на закрытие — крестик,
    /// щелчок по затемнению или Esc внутри панели. Ставится на вид
    /// вызывающего через обёртку над слабой ссылкой (`docs/GPUI-KIT.md` §3.2).
    pub fn on_close<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> HelpPanel
    where
        V: 'static,
    {
        let handler = Rc::new(RefCell::new(handler));
        let view = cx.entity().downgrade();
        self.core = Some(Rc::new(move |window, cx| {
            let handler = Rc::clone(&handler);
            let _ = view.update(cx, |view, cx| handler.borrow_mut()(view, window, cx));
        }));
        self
    }

    /// Id крестика панели (для тестов и ходов фокуса вызывающего).
    fn close_id(&self) -> ElementId {
        ElementId::named_usize(self.id, usize::MAX)
    }

    /// Id пункта списка по индексу.
    fn item_id(&self, index: usize) -> ElementId {
        ElementId::named_usize(self.id, index)
    }
}

impl RenderOnce for HelpPanel {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let rows = self.items.len();
        let (panel_h, list_h) = help_layout(self.window_height, rows, self.reserved_bottom_h);
        let panel_w = help_panel_width(self.content_width);
        let handles = Rc::new(self.handles.clone());
        let scroll = self.scroll.clone();
        let page = help_visible_rows(list_h);
        debug_assert!(
            handles.is_empty() || handles.len() == rows + 1,
            "панель справки {}: ручек {} на {} пунктов (нужна одна на крестик и каждый пункт)",
            self.id,
            handles.len(),
            rows
        );

        // Общая колонка клавиш под самый широкий набор: описания на одном x.
        let keys_width = self
            .items
            .iter()
            .map(|item| combo_width(&item.keys.iter().map(|key| key_text_width(window, key)).collect::<Vec<_>>()))
            .fold(0.0f32, f32::max);

        // Ход фокуса стрелками внутри панели: фокус + прокрутка одним ядром.
        // Захваты — свои клоны (`Rc` ручек и ручка прокрутки), чтобы ядро
        // жило в `'static`-обработчиках клавиш ниже.
        let move_handles = Rc::clone(&handles);
        let move_scroll = scroll.clone();
        let move_focus = move |from_focus: usize, key: &str, window: &mut Window, cx: &mut App| {
            let target = help_move(from_focus, rows, key, page);
            if target == from_focus {
                return;
            }
            if let Some(handle) = move_handles.get(target) {
                handle.focus(window, cx);
            }
            if let Some(item) = help_item_of_focus(target)
                && let Some(scroll) = &move_scroll
            {
                scroll.scroll_to_item(item);
            }
        };
        let move_focus = Rc::new(move_focus);

        // Затемнение на весь родительский экран: клик по нему — закрытие.
        let mut backdrop = div()
            .id(ElementId::named_usize(self.id, usize::MAX - 2))
            .absolute()
            .inset_0()
            .bg(col(backdrop_color(&palette)));
        if let Some(core) = &self.core {
            let on_backdrop = Rc::clone(core);
            backdrop = backdrop.on_click(move |_event, window, cx| fire_close(&on_backdrop, window, cx));
        }

        // Шапка: заголовок слева, крестик 24×24 справа (место шапки 24).
        let mut close = div()
            .id(self.close_id())
            .role(Role::Button)
            .aria_label(self.close_name.clone())
            .w(sizes::px(HELP_HEADER_H))
            .h(sizes::px(HELP_HEADER_H))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .child(Icon::Close.element(sizes::px(HELP_CLOSE_ICON), col(palette.text)));
        if !self.close_name.is_empty() {
            // Подсказка крестика — его же имя, как у IconButton набора.
            let tip = self.close_name.clone();
            close = close.tooltip(move |_window, _cx| {
                gpui::AnyView::from(_cx.new(|_cx| HelpTip { text: tip.clone(), palette }))
            });
        }
        if let Some(handle) = handles.first() {
            close = close.focusable().track_focus(handle);
            close = focus_ring(close, &palette);
        }
        close = close.cursor_pointer().hover(move |style| style.bg(col(palette.hover)));
        if let Some(core) = &self.core {
            let on_close_click = Rc::clone(core);
            close = close.on_click(move |_event, window, cx| fire_close(&on_close_click, window, cx));
            let on_close_invoke = Rc::clone(core);
            close = close.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                fire_close(&on_close_invoke, window, cx);
            });
            let on_close_key = Rc::clone(core);
            let move_close = Rc::clone(&move_focus);
            close = close.on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    fire_close(&on_close_key, window, cx);
                } else {
                    move_close(0, &event.keystroke.key, window, cx);
                }
            });
        }
        let header = div()
            .h(sizes::px(HELP_HEADER_H))
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .font(TextRole::semibold(14.0).font())
                    .text_size(TextRole::semibold(14.0).size_px())
                    .text_color(col(palette.text))
                    .child(self.title.clone()),
            )
            .child(close);

        // Список: прокручивается только он; шапка и примечание закреплены.
        let scroll_id = ElementId::named_usize(self.id, usize::MAX - 1);
        let mut list = div()
            .id(scroll_id)
            .flex_none()
            .w_full()
            .h(sizes::px(list_h))
            .flex()
            .flex_col()
            .gap(sizes::px(HELP_ROW_GAP))
            .overflow_y_scroll();
        if let Some(scroll) = &scroll {
            list = list.track_scroll(scroll);
        }
        for (index, item) in self.items.iter().enumerate() {
            let focus_index = index + 1;
            debug_assert!(
                handles.is_empty() || handles.get(focus_index).is_some(),
                "пункт {} панели {} без ручки фокуса",
                index,
                self.id
            );
            let mut row = div()
                .id(self.item_id(index))
                .role(Role::ListItem)
                .aria_label(item.name.clone())
                .w_full()
                .h(sizes::px(HELP_ROW_H))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .rounded(sizes::px(sizes::RADIUS_CONTROL));
            if let Some(handle) = handles.get(focus_index) {
                row = row.focusable().track_focus(handle);
                row = focus_ring(row, &palette);
                let on_focus_click = handle.clone();
                row = row.cursor_pointer().on_click(move |_event, window, cx| on_focus_click.focus(window, cx));
            }
            if let Some(core) = &self.core {
                let on_escape = Rc::clone(core);
                let move_item = Rc::clone(&move_focus);
                row = row.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        fire_close(&on_escape, window, cx);
                    } else {
                        move_item(focus_index, &event.keystroke.key, window, cx);
                    }
                });
            }
            // Колонка клавиш общей ширины; описания — на одном x справа от неё.
            let mut key_row = div().flex().flex_row().items_center().gap(sizes::px(HELP_KEY_GAP));
            for key in &item.keys {
                key_row = key_row.child(Kbd::decorative(palette, key.clone()));
            }
            row = row
                .child(div().w(sizes::px(keys_width)).flex_none().mr(sizes::px(HELP_KEYS_GAP)).child(key_row))
                .child(
                    div()
                        .flex_1()
                        .min_w(sizes::px(0.0))
                        .truncate()
                        .font(NOTE.font())
                        .text_size(NOTE.size_px())
                        .text_color(col(palette.weak))
                        .child(item.label.clone()),
                );
            list = list.child(row);
        }

        // Примечание внизу: закреплено, одна обрезанная строка 11.5 faint.
        let note = div().h(sizes::px(HELP_NOTE_H)).flex_none().flex().items_center().child(
            div()
                .flex_1()
                .min_w(sizes::px(0.0))
                .truncate()
                .font(TextRole::new(11.5).font())
                .text_size(TextRole::new(11.5).size_px())
                .text_color(col(palette.faint))
                .child(self.note.clone()),
        );

        let panel = div()
            .id(ElementId::named_usize(self.id, usize::MAX - 3))
            .absolute()
            .right(sizes::px(HELP_PANEL_RIGHT))
            .bottom(sizes::px(self.reserved_bottom_h + HELP_PANEL_ABOVE))
            .w(sizes::px(panel_w))
            .h(sizes::px(panel_h))
            .flex()
            .flex_col()
            .p(sizes::px(HELP_PAD))
            .gap(sizes::px(0.0))
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .border_1()
            .border_color(col(palette.border_strong))
            .bg(col(palette.popup))
            .shadow(vec![palette.popup_shadow()])
            .role(Role::Dialog)
            .aria_label(self.title.clone())
            .child(header)
            .child(div().h(sizes::px(HELP_GAP)).flex_none())
            .child(list)
            .child(div().h(sizes::px(HELP_NOTE_GAP)).flex_none())
            .child(note);

        div().absolute().inset_0().child(backdrop).child(panel)
    }
}

/// Вид подсказки крестика панели: всплывающий слой набора (`popup`, рамка
/// `border_strong`, поля баннера), текст — имя крестика целиком.
struct HelpTip {
    text: SharedString,
    palette: Palette,
}

impl gpui::Render for HelpTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<'_, HelpTip>) -> impl IntoElement {
        let palette = self.palette;
        div()
            .px(sizes::px(sizes::BANNER_PAD_X))
            .py(sizes::px(sizes::BANNER_PAD_Y))
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .border_1()
            .border_color(col(palette.border_strong))
            .bg(col(palette.popup))
            .font(NOTE.font())
            .text_size(NOTE.size_px())
            .text_color(col(palette.text))
            .child(self.text.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;

    /// Числа панели — константы egui-образца (`hints_ext`).
    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn help_numbers_match_anvil_ui() {
        assert_eq!(HELP_PAD, 12.0);
        assert_eq!(HELP_HEADER_H, 24.0);
        assert_eq!(HELP_GAP, 8.0);
        assert_eq!(HELP_ROW_H, 22.0);
        assert_eq!(HELP_ROW_GAP, 2.0);
        assert_eq!(HELP_NOTE_GAP, 4.0);
        assert_eq!(HELP_NOTE_H, 16.0);
        assert_eq!(HELP_PANEL_W, 300.0);
        assert_eq!(HELP_PANEL_MIN_W, 220.0);
        assert_eq!(HELP_PANEL_RIGHT, 14.0);
        assert_eq!(HELP_PANEL_ABOVE, 12.0);
        assert_eq!(HELP_PANEL_MIN_H, 96.0);
        assert_eq!(HELP_KEYS_GAP, 8.0);
        assert_eq!(HELP_KEY_GAP, 4.0);
    }

    /// Раскладка — формула egui-образца: восемь пунктов на обычном окне дают
    /// панель 266 (поля 24 + шапка 24 + зазор 8 + строки 190 + зазор 4 +
    /// примечание 16), список — все строки (190).
    #[test]
    fn help_layout_on_a_tall_window() {
        assert_eq!(help_rows_height(0), 0.0);
        assert_eq!(help_rows_height(1), 22.0);
        assert_eq!(help_rows_height(8), 8.0 * 22.0 + 7.0 * 2.0);
        let (panel_h, list_h) = help_layout(700.0, 8, 44.0);
        assert_eq!(panel_h, 266.0);
        assert_eq!(list_h, 190.0);
        // Один пункт: панель только под него.
        let (panel_one, list_one) = help_layout(700.0, 1, 44.0);
        assert_eq!(panel_one, 12.0 * 2.0 + 24.0 + 8.0 + 22.0 + 4.0 + 16.0);
        assert_eq!(list_one, 22.0);
    }

    /// Низкое окно: панель упирается в место над зарезервированной зоной
    /// (пол 96 даже при крошечном окне), список сжимается, остальное закреплено.
    #[test]
    fn help_layout_on_a_short_window() {
        let (panel_h, list_h) = help_layout(220.0, 8, 44.0);
        assert_eq!(panel_h, 220.0 - 44.0 - 20.0);
        assert_eq!(list_h, panel_h - 24.0 - 24.0 - 8.0 - 4.0 - 16.0);
        let (floor_h, floor_list) = help_layout(80.0, 8, 44.0);
        assert_eq!(floor_h, 96.0, "пол панели 96");
        assert_eq!(floor_list, 96.0 - 24.0 - 24.0 - 8.0 - 4.0 - 16.0);
        // Пустой список на высоком окне: панель — только шапка и примечание.
        let (empty_h, empty_list) = help_layout(700.0, 0, 44.0);
        assert_eq!(empty_h, 24.0 + 24.0 + 8.0 + 0.0 + 4.0 + 16.0);
        assert_eq!(empty_list, 0.0);
    }

    /// Ширина панели: 300 на обычном месте, пол 220 на узком, место минус 28.
    #[test]
    fn help_panel_width_clamps_to_the_place() {
        assert_eq!(help_panel_width(420.0), 300.0);
        assert_eq!(help_panel_width(1000.0), 300.0);
        assert_eq!(help_panel_width(328.0), 300.0);
        assert_eq!(help_panel_width(300.0), 272.0);
        assert_eq!(help_panel_width(240.0), 220.0);
        assert_eq!(help_panel_width(100.0), 220.0);
    }

    /// Ход фокуса: стрелки без круга до краёв, Home — крестик, End — последний,
    /// страницы — видимыми строками; неклавишные имена фокус не двигают.
    #[test]
    fn help_focus_moves_and_clamps() {
        assert_eq!(help_move(0, 8, "down", 3), 1);
        assert_eq!(help_move(8, 8, "down", 3), 8, "низ — край без круга");
        assert_eq!(help_move(8, 8, "up", 3), 7);
        assert_eq!(help_move(0, 8, "up", 3), 0);
        assert_eq!(help_move(4, 8, "right", 3), 5);
        assert_eq!(help_move(4, 8, "left", 3), 3);
        assert_eq!(help_move(4, 8, "home", 3), 0);
        assert_eq!(help_move(4, 8, "end", 3), 8);
        assert_eq!(help_move(1, 8, "pagedown", 3), 4);
        assert_eq!(help_move(7, 8, "pagedown", 3), 8);
        assert_eq!(help_move(5, 8, "pageup", 3), 2);
        assert_eq!(help_move(1, 8, "pageup", 3), 0);
        assert_eq!(help_move(3, 8, "enter", 3), 3);
        assert_eq!(help_move(3, 0, "down", 3), 0, "пустой список: только крестик");
        assert_eq!(help_item_of_focus(0), None);
        assert_eq!(help_item_of_focus(1), Some(0));
        assert_eq!(help_item_of_focus(9), Some(8));
    }

    /// Видимые строки списка по его высоте: полные строки 22 через зазор 2.
    #[test]
    fn visible_rows_count_full_rows() {
        assert_eq!(help_visible_rows(190.0), 8);
        assert_eq!(help_visible_rows(22.0), 1);
        assert_eq!(help_visible_rows(21.0), 1, "неполная — всё равно одна целью страницы");
        assert_eq!(help_visible_rows(0.0), 1);
        assert_eq!(help_visible_rows(46.0), 2);
        assert_eq!(help_visible_rows(45.0), 1);
    }

    /// Колонка клавиш: чип = подпись + 10, между чипами 4 (как расчёт там).
    #[test]
    fn keys_column_width_formula() {
        assert_eq!(combo_width(&[]), 0.0);
        assert_eq!(combo_width(&[20.0]), 30.0);
        assert_eq!(combo_width(&[20.0, 10.0, 30.0]), 30.0 + 4.0 + 20.0 + 4.0 + 40.0);
    }

    /// Затемнение: 120/255 тёмная, 50/255 светлая — числа egui-образца.
    #[test]
    fn backdrop_alphas_match_the_sample() {
        let dark = backdrop_color(&Palette::new(true, Accent::BLUE));
        let light = backdrop_color(&Palette::new(false, Accent::BLUE));
        assert!((dark.a - 120.0 / 255.0).abs() < 1e-6);
        assert!((light.a - 50.0 / 255.0).abs() < 1e-6);
        assert_eq!((dark.r, dark.g, dark.b), (0.0, 0.0, 0.0));
    }

    /// Пункт: имя обязательно и владеюще; клавиши — подписи чипов.
    #[test]
    fn help_item_defaults() {
        let item = HelpItem::with_keys("Ctrl K: Открыть настройки", "Открыть настройки", &["Ctrl", "K"]);
        assert_eq!(&*item.name, "Ctrl K: Открыть настройки");
        assert_eq!(&*item.label, "Открыть настройки");
        assert_eq!(item.keys.len(), 2);
        assert_eq!(&*item.keys[0], "Ctrl");
        let owned = {
            let dynamic = format!("{}: {}", "F1", "Справка");
            HelpItem::new(dynamic, "Справка")
        };
        assert_eq!(&*owned.name, "F1: Справка");
        assert!(owned.keys.is_empty());
    }
}
