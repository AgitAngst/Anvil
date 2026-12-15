//! Дополнительные контролы настроек: равные вкладки во всю ширину
//! ([`EvenTabs`]), текстовое действие без подложки ([`TextAction`]),
//! именованное текстовое поле с моноширинным видом, подсказкой и ошибкой
//! ([`NamedTextField`] поверх [`crate::input::TextInput`]) и строки ошибки /
//! предупреждения под полем ([`ErrorLine`], [`WarningLine`]) — аналоги
//! `even_tabs`, `text_action`, `text_field_named`, `error_line` и
//! `warning_line` в `anvil-ui` (`crates/anvil-ui/src/controls_ext.rs`,
//! ветка `kit/integration`).
//!
//! Числа и цвета — те же, что в egui-наборе: вкладки высотой 28, линия
//! `border` снизу, выбранная — полоска `accent` 3 px во всю свою треть поверх
//! линии, подпись по центру своей области, выбранная полужирным 14 `text`,
//! невыбранная `weak` (под курсором `text`); текстовое действие — высота 24,
//! подпись 14 (полужирным — главная), отключённое `faint` без курсора-руки;
//! поле — фон `field`, рамка `border`, в фокусе акцент, при ошибке `danger`
//! старше фокуса, моноширинный текст 13, подсказка `faint` (подробно —
//! [`crate::input::TextInput`], редактор здесь не дублируется); строка
//! ошибки/предупреждения — значок 14 и текст 13 одним тоном.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1), как у остальных
//! компонентов набора: имя группы и каждого варианта — обязательные аргументы,
//! роль и состояние ставит конструктор при отрисовке (вкладки —
//! `TabList`/`Tab` с `aria_selected`, действие — `Button`, поле —
//! `TextInput` с именем и значением, строки — `Label`). Палитра обязательна,
//! ручки фокуса с остановкой Tab хранит вид программы; включённый элемент
//! без ручки — ошибка в отладочной сборке. Состояние набора не хранит:
//! выбранную вкладку, ошибку и текст задаёт вызывающий каждый кадр.
//!
//! Вкладки здесь статичны (полоска не ездит): в egui-образце её тоже нет, а
//! полёт по замеренным подписям — у [`crate::choice::Tabs`], чьи вкладки
//! не равной ширины. Стрелки и Home/End у равных вкладок двигают фокус и
//! выбор по кругу, как у `Tabs`.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod controls;
//! pub use controls::{ErrorLine, EvenTabOption, EvenTabs, NamedTextField, TextAction, WarningLine};
//!
//! // равные вкладки страницы настроек:
//! EvenTabs::new(palette, "settings-tabs", tr(lang, "Разделы настроек"),
//!     vec![EvenTabOption::new(tr(lang, "Общие")), EvenTabOption::new(tr(lang, "Профили"))], self.tab)
//!     .available_width(width_px)
//!     .focus_handles(tab_handles)
//!     .on_select(cx, |this, index, _w, _cx| { this.tab = index; })
//!
//! // поле с ошибкой (сущность создаётся один раз в виде):
//! //   field: NamedTextField = NamedTextField::new(cx, palette, ElementId::from("path"),
//! //       tr(lang, "Папка"), focus, true, has_error, tr(lang, "C:\\…"))
//! // при вводе с обработчиком — NamedTextField::wrap(entity) поверх своего TextInput.
//! // отрисовка: поле, под ним строка ошибки, рядом текстовое действие:
//! self.field.clone()
//! ErrorLine::new(palette, "path-error", error_text)
//! TextAction::new(palette, "apply", tr(lang, "Применить")).focus(focus_apply)
//!     .on_click(cx, move |this, _w, _cx| this.apply())
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, App, ClickEvent, Context, ElementId, Entity, FocusHandle, KeyDownEvent, Rgba, Role, SharedString,
    Window, div,
};

use crate::a11y::focus_ring;
use crate::icons::Icon;
use crate::input::TextInput;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, NOTE, Role as TextRole};

/// Высота ряда равных вкладок, px (как `28.0` в egui-`even_tabs`).
pub const EVEN_TABS_H: f32 = 28.0;
/// Высота полоски выбранной равной вкладки, px (как `rect.bottom() - 3.0` там).
pub const EVEN_TAB_BAR_H: f32 = 3.0;
/// Высота текстового действия, px (как слот `24.0` в egui-`text_action`).
pub const TEXT_ACTION_H: f32 = 24.0;
/// Значок строки ошибки/предупреждения, px (как слот `14.0` в egui).
pub const TONE_LINE_ICON: f32 = 14.0;
/// Зазор между значком и текстом строки ошибки/предупреждения, px.
pub const TONE_LINE_GAP: f32 = 5.0;

/// Цвет GPUI из канала палитры (как `col` в остальных компонентах набора).
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Прозрачный цвет: полоска невыбранной вкладки (место сохраняется).
const TRANSPARENT: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };

// ─── Равные вкладки ──────────────────────────────────────────────────────────

/// Одна равная вкладка. Имя для диктора — обязательный аргумент; подпись по
/// умолчанию совпадает с ним.
#[derive(Debug, Clone, PartialEq)]
pub struct EvenTabOption {
    label: SharedString,
    name: SharedString,
}

impl EvenTabOption {
    /// Вкладка с именем `name` для диктора.
    pub fn new(name: impl Into<SharedString>) -> EvenTabOption {
        let name: SharedString = name.into();
        EvenTabOption { label: name.clone(), name }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> EvenTabOption {
        self.label = label.into();
        self
    }
}

/// Единое ядро выбора равного ряда: получает индекс. Мышь, Enter/Space
/// (клик синтезирует GPUI), стрелки и Invoke идут в [`fire_even`](fire) сюда.
type EvenCore = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Куда ведёт клавиша в равном ряду: следующий/предыдущий по кругу или край.
/// Enter/Space сюда нет сознательно: их клик синтезирует GPUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EvenDirection {
    Next,
    Prev,
    First,
    Last,
}

fn even_key_direction(key: &str) -> Option<EvenDirection> {
    match key {
        "right" | "arrowright" | "down" | "arrowdown" => Some(EvenDirection::Next),
        "left" | "arrowleft" | "up" | "arrowup" => Some(EvenDirection::Prev),
        "home" => Some(EvenDirection::First),
        "end" => Some(EvenDirection::Last),
        _ => None,
    }
}

/// Цель по направлению в ряду без отключённых: по кругу, край — первый/последний.
fn even_target(count: usize, from: usize, direction: EvenDirection) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match direction {
        EvenDirection::First => Some(0),
        EvenDirection::Last => Some(count - 1),
        EvenDirection::Next => Some(if from + 1 < count { from + 1 } else { 0 }),
        EvenDirection::Prev => Some(if from == 0 { count - 1 } else { from - 1 }),
    }
}

/// Позвать ядро выбора, только если вкладка ещё не выбрана.
fn fire(core: &EvenCore, selected: usize, index: usize, window: &mut Window, cx: &mut App) {
    if index != selected {
        core(index, window, cx);
    }
}

/// Вкладки равной ширины на всю доступную ширину (`even_tabs` в egui-наборе):
/// каждая занимает равную долю, подпись — по центру своей области и не
/// сдвигается при смене выбранной, полоска `accent` 3 px — во всю выбранную
/// область поверх линии `border`. Ширину задаёт вызывающий
/// `.available_width(px)` (у `RenderOnce` доступной ширины родителя нет);
/// без неё ряд растянется родителем, а каждая вкладка возьмёт равную долю
/// через `flex_1`.
///
/// Обработчик ровно один раз на смену: повторный выбор текущей вкладки
/// события не даёт ни по одному каналу.
#[derive(gpui::IntoElement)]
pub struct EvenTabs {
    palette: Palette,
    id: &'static str,
    name: &'static str,
    options: Vec<EvenTabOption>,
    selected: usize,
    handles: Vec<FocusHandle>,
    core: Option<EvenCore>,
    available_width: Option<f32>,
}

impl EvenTabs {
    /// Ряд с именем группы `name` для диктора, обязательной палитрой и
    /// выбранным индексом `selected` (вне диапазона ни одна не выбрана,
    /// полоски нет).
    pub fn new(
        palette: Palette,
        id: &'static str,
        name: &'static str,
        options: Vec<EvenTabOption>,
        selected: usize,
    ) -> EvenTabs {
        debug_assert!(!name.is_empty(), "равные вкладки без имени группы: {id}");
        EvenTabs { palette, id, name, options, selected, handles: Vec::new(), core: None, available_width: None }
    }

    /// Доступная ширина ряда, px: ряд встанет ровно на неё.
    pub fn available_width(mut self, px: f32) -> EvenTabs {
        self.available_width = Some(px.max(0.0));
        self
    }

    /// Ручка фокуса на каждую вкладку, по числу вкладок
    /// ([`crate::a11y::tab_stop_handle`] из состояния вида).
    pub fn focus_handles(mut self, handles: Vec<FocusHandle>) -> EvenTabs {
        self.handles = handles;
        self
    }

    /// Обработчик смены вкладки: ровно один раз на смену — мышью,
    /// Enter/Space, стрелками/Home/End и Invoke. Повторный выбор текущей
    /// вкладки обработчик не зовёт.
    pub fn on_select<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
    ) -> EvenTabs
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

impl RenderOnce for EvenTabs {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let handles = Rc::new(self.handles.clone());
        let count = self.options.len();

        let mut row = div()
            .id(self.id)
            .role(Role::TabList)
            .aria_label(self.name.to_owned())
            .flex()
            .flex_row()
            .h(sizes::px(EVEN_TABS_H))
            .border_b_1()
            .border_color(col(palette.border));
        if let Some(width) = self.available_width {
            row = row.w(sizes::px(width));
        }

        for (index, option) in self.options.iter().enumerate() {
            let selected = index == self.selected;
            let role: TextRole = if selected { TextRole::semibold(BODY.size) } else { BODY };
            let fg = if selected { palette.text } else { palette.weak };
            debug_assert!(
                handles.get(index).is_some(),
                "равная вкладка {} без ручки фокуса: передайте .focus_handles(tab_stop_handle на каждую вкладку)",
                self.id
            );
            let mut tab = div()
                .id(ElementId::named_usize(self.id, index))
                .role(Role::Tab)
                .aria_label(option.name.clone())
                .aria_selected(selected)
                .flex_1()
                .min_w(sizes::px(0.0))
                .h_full()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .rounded(sizes::px(sizes::RADIUS_CONTROL))
                .font(role.font())
                .text_size(role.size_px())
                .text_color(col(fg))
                .child(option.label.clone());
            // Полоска во всю область выбранной трети поверх нижней линии.
            tab = tab.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(sizes::px(EVEN_TAB_BAR_H))
                    .rounded(sizes::px(1.0))
                    .bg(col(if selected { palette.accent } else { TRANSPARENT })),
            );
            if !selected {
                tab = tab.hover(move |style| style.text_color(col(palette.text)));
            }
            if let Some(handle) = handles.get(index) {
                tab = tab.focusable().track_focus(handle);
                tab = focus_ring(tab, &palette);
            }
            tab = tab.cursor_pointer();
            if let Some(core) = &self.core {
                let on_click = Rc::clone(core);
                let sel = self.selected;
                tab = tab.on_click(move |_event, window, cx| fire(&on_click, sel, index, window, cx));
                let on_invoke = Rc::clone(core);
                let sel = self.selected;
                tab = tab.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                    fire(&on_invoke, sel, index, window, cx);
                });
                let on_key = Rc::clone(core);
                let key_handles = Rc::clone(&handles);
                let sel = self.selected;
                tab = tab.on_key_down(move |event: &KeyDownEvent, window, cx| {
                    let Some(direction) = even_key_direction(&event.keystroke.key) else { return };
                    let Some(target) = even_target(count, index, direction) else { return };
                    if let Some(handle) = key_handles.get(target) {
                        handle.focus(window, cx);
                    }
                    fire(&on_key, sel, target, window, cx);
                });
            }
            row = row.child(tab);
        }
        row
    }
}

// ─── Текстовое действие ──────────────────────────────────────────────────────

/// Личность текстового действия: статическая пара или списочная — как у
/// [`crate::buttons::Button`], роль и имя ставит общий путь.
enum ActionIdentity {
    Static { id: &'static str, name: &'static str },
    Owned { id: ElementId, name: SharedString },
}

impl ActionIdentity {
    fn id(&self) -> ElementId {
        match self {
            ActionIdentity::Static { id, .. } => ElementId::from(*id),
            ActionIdentity::Owned { id, .. } => id.clone(),
        }
    }
    fn name(&self) -> SharedString {
        match self {
            ActionIdentity::Static { name, .. } => SharedString::from(*name),
            ActionIdentity::Owned { name, .. } => name.clone(),
        }
    }
}

/// Единое ядро активации текстового действия (мышь, Enter/Space через
/// синтезированный клик GPUI, Invoke — одним каналом, как у кнопок набора).
type ActionCore = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Текстовое действие без подложки (`text_action` в egui-наборе): подпись
/// высотой 24, главная — полужирным 14, обычная — обычным; цвет задаёт
/// вызывающий токеном переданной палитры, отключённая — `faint` без
/// курсора-руки, фокуса и обработчиков. Роль `Button` и имя ставит
/// конструктор; видимая рамка фокуса — 2 px `accent_text`, как у кнопок.
#[derive(gpui::IntoElement)]
pub struct TextAction {
    identity: ActionIdentity,
    palette: Palette,
    label: SharedString,
    semibold: bool,
    color: Option<Rgba>,
    disabled: bool,
    focus: Option<FocusHandle>,
    handler: Option<ActionCore>,
}

impl TextAction {
    /// Действие: палитра, `id` и имя для диктора обязательны. Подпись по
    /// умолчанию совпадает с именем, цвет — `text`.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> TextAction {
        TextAction::from_identity(ActionIdentity::Static { id, name }, palette, SharedString::from(name))
    }

    /// Действие в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> TextAction {
        let name: SharedString = name.into();
        TextAction::from_identity(ActionIdentity::Owned { id, name: name.clone() }, palette, name)
    }

    fn from_identity(identity: ActionIdentity, palette: Palette, label: SharedString) -> TextAction {
        debug_assert!(!identity.name().is_empty(), "текстовое действие без имени для диктора");
        TextAction {
            identity,
            palette,
            label,
            semibold: false,
            color: None,
            disabled: false,
            focus: None,
            handler: None,
        }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> TextAction {
        self.label = label.into();
        self
    }

    /// Полужирная подпись (главное действие строки, как `semibold: true` там).
    pub fn semibold(mut self, semibold: bool) -> TextAction {
        self.semibold = semibold;
        self
    }

    /// Цвет подписи — токен переданной палитры (по умолчанию `text`;
    /// у отключённого всегда `faint`).
    pub fn color(mut self, color: Rgba) -> TextAction {
        self.color = Some(color);
        self
    }

    /// Отключённое действие: подпись `faint`, без фокуса, остановки Tab,
    /// курсора-руки и обработчиков. Узел с ролью и именем в дереве остаётся.
    pub fn disabled(mut self, disabled: bool) -> TextAction {
        self.disabled = disabled;
        self
    }

    /// Ручка фокуса с остановкой Tab из состояния вида. Необязательна только
    /// у отключённого действия.
    pub fn focus(mut self, focus: FocusHandle) -> TextAction {
        self.focus = Some(focus);
        self
    }

    /// Обработчик активации: клик мыши, Enter/Space и Invoke из дерева —
    /// ровно один раз на нажатие (общее ядро, как у [`crate::buttons::Button`]).
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> TextAction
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

impl RenderOnce for TextAction {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        debug_assert!(
            self.disabled || self.focus.is_some(),
            "текстовое действие {} без ручки фокуса: передайте .focus(tab_stop_handle)",
            self.identity.id()
        );
        let role: TextRole = if self.semibold { TextRole::semibold(BODY.size) } else { BODY };
        let fg = if self.disabled { palette.faint } else { self.color.unwrap_or(palette.text) };
        let mut element = div()
            .id(self.identity.id())
            .role(Role::Button)
            .aria_label(self.identity.name())
            .h(sizes::px(TEXT_ACTION_H))
            .flex()
            .flex_none()
            .flex_row()
            .items_center()
            .whitespace_nowrap()
            .font(role.font())
            .text_size(role.size_px())
            .text_color(col(fg))
            .child(self.label.clone());
        if !self.disabled {
            element = element.cursor_pointer();
            if let Some(handle) = &self.focus {
                element = element.focusable().track_focus(handle);
                element = focus_ring(element, &palette);
            }
            if let Some(handler) = &self.handler {
                let on_click = Rc::clone(handler);
                element = element.on_click(move |event, window, cx| on_click(event, window, cx));
                let on_invoke = Rc::clone(handler);
                element = element.on_a11y_action(AccessibleAction::Click, move |_data, window, cx| {
                    on_invoke(&ClickEvent::default(), window, cx);
                });
            }
        }
        element
    }
}

// ─── Именованное поле ────────────────────────────────────────────────────────

/// Именованное однострочное поле настроек поверх готового
/// [`TextInput`] набора: редактор (текст, выделение, IME, вставка) не
/// дублируется, обёртка — только создание сущности один раз с нужными
/// видом и состоянием и перерисовка её каждый кадр.
///
/// Соответствие egui-`text_field_named(seed, value, mono, error, hint, label)`:
/// `name` — доступное имя поля (обязательный аргумент, пустое не собирается),
/// `hint` — подсказка пустого поля, `mono` — моноширинный текст 13,
/// `error` — рамка `danger` старше фокуса; строку ошибки под полем ставит
/// вызывающий ([`ErrorLine`]).
///
/// Два пути создания: [`NamedTextField::new`] сам создаёт сущность в виде
/// программы (обработчики смены текста при этом не вешают — значение читают
/// [`NamedTextField::text_value`]/вызовы по событию вида), а
/// [`NamedTextField::wrap`] оборачивает сущность, созданную вызывающим со
/// своими `on_change`/`on_submit`, — для экранов, которым ввод нужен сразу.
#[derive(Clone, gpui::IntoElement)]
pub struct NamedTextField {
    input: Entity<TextInput>,
}

impl NamedTextField {
    /// Создать поле в состоянии вида: сущность живёт в этом типе и
    /// переиспользуется каждый кадр (создаётся один раз, не на каждый рендер).
    /// `id` элемента задаёт вызывающий стабильным; имя для диктора, моноширинность,
    /// ошибку и подсказку ставит конструктор.
    #[allow(clippy::too_many_arguments)]
    pub fn new<V>(
        cx: &mut Context<V>,
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        focus: FocusHandle,
        mono: bool,
        error: bool,
        hint: impl Into<SharedString>,
    ) -> NamedTextField
    where
        V: 'static,
    {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "именованное поле без имени для диктора: {id}");
        let input = cx.new(|_cx| {
            TextInput::new(palette, name, focus)
                .element_id(id)
                .mono(mono)
                .error(error)
                .placeholder(hint.into())
                .clearable(false)
        });
        NamedTextField { input }
    }

    /// Оборачивать готовую сущность поля, собранную вызывающим со своими
    /// обработчиками (моноширинность и ошибку тогда ставят на самом
    /// `TextInput` при создании — `.mono(..)`/`.error(..)`).
    pub fn wrap(input: Entity<TextInput>) -> NamedTextField {
        NamedTextField { input }
    }

    /// Сущность вложенного поля (для чтения значения и своих действий вида).
    pub fn input(&self) -> Entity<TextInput> {
        self.input.clone()
    }

    /// Ручка фокуса вложенного поля.
    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle()
    }

    /// Текущий текст поля.
    pub fn text_value(&self, cx: &App) -> String {
        self.input.read(cx).text_value().to_owned()
    }

    /// Показана ли ошибка поля сейчас (после создания/`set_error`).
    pub fn has_error(&self, cx: &App) -> bool {
        self.input.read(cx).has_error()
    }

    /// Сменить ошибку поля на ходу: рамка `danger` старше фокуса, текст и
    /// выделение не трогаются. Звать из обработчика вида, не из рендера.
    pub fn set_error(&self, error: bool, cx: &mut App) {
        let input = self.input.clone();
        input.update(cx, |this, cx| this.set_error(error, cx));
    }

    /// Сменить моноширинность на ходу (текст и выделение не трогаются).
    pub fn set_mono(&self, mono: bool, cx: &mut App) {
        let input = self.input.clone();
        input.update(cx, |this, cx| this.set_mono(mono, cx));
    }

    /// Сменить палитру на ходу (тема/акцент программы), как
    /// [`TextInput::set_palette`]: текст, выделение и ошибка не трогаются.
    pub fn set_palette(&self, palette: Palette, cx: &mut App) {
        let input = self.input.clone();
        input.update(cx, |this, cx| this.set_palette(palette, cx));
    }

    /// Перелокализовать имя для диктора и подсказку пустого поля на ходу
    /// (смена языка), как [`TextInput::set_localization`]: текст и выделение
    /// не трогаются; `id` элемента при заданном [`NamedTextField::new`] не
    /// меняется. Подсказку отдельно по-прежнему меняет
    /// [`NamedTextField::set_hint`].
    pub fn set_localization(&self, name: impl Into<SharedString>, hint: impl Into<SharedString>, cx: &mut App) {
        let name: SharedString = name.into();
        let hint: SharedString = hint.into();
        let input = self.input.clone();
        input.update(cx, |this, cx| this.set_localization(name, hint, cx));
    }

    /// Сменить подсказку пустого поля на ходу.
    pub fn set_hint(&self, hint: impl Into<SharedString>, cx: &mut App) {
        let hint: SharedString = hint.into();
        let input = self.input.clone();
        input.update(cx, |this, cx| this.set_placeholder(hint, cx));
    }

    /// Программно задать текст (одна строка, каретка в конец).
    pub fn set_value(&self, text: &str, window: &mut Window, cx: &mut App) {
        let input = self.input.clone();
        input.update(cx, |this, cx| this.set_value(text, window, cx));
    }
}

impl RenderOnce for NamedTextField {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.input
    }
}

// ─── Строки ошибки и предупреждения ──────────────────────────────────────────

/// Общее ядро строки тона: значок предупреждения 14 тоном и текст 13 тем же
/// тоном с зазором 5 — один тон на значок и текст, цвет не единственный
/// носитель смысла (значок и текст рядом). Имя для диктора — сообщение
/// вызывающего (уже переведённое); подпись по умолчанию совпадает с ним.
#[derive(gpui::IntoElement)]
struct ToneLine {
    id: ElementId,
    name: SharedString,
    label: SharedString,
    color: Rgba,
}

impl ToneLine {
    fn new(id: impl Into<ElementId>, name: impl Into<SharedString>, color: Rgba) -> ToneLine {
        let name: SharedString = name.into();
        debug_assert!(!name.is_empty(), "строка тона без текста для диктора");
        ToneLine { id: id.into(), name: name.clone(), label: name, color }
    }

    fn label(mut self, label: impl Into<SharedString>) -> ToneLine {
        self.label = label.into();
        self
    }
}

impl RenderOnce for ToneLine {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div()
            .id(self.id)
            .role(Role::Label)
            .aria_label(self.name)
            .flex()
            .flex_row()
            .items_center()
            .child(div().flex_none().child(Icon::Warning.element(sizes::px(TONE_LINE_ICON), col(self.color))))
            .child(div().w(sizes::px(TONE_LINE_GAP)).flex_none())
            .child(
                div()
                    .flex_none()
                    .font(NOTE.font())
                    .text_size(NOTE.size_px())
                    .text_color(col(self.color))
                    .child(self.label),
            )
    }
}

/// Ошибка поля: блокирующая причина красным под полем (само поле при этом —
/// с рамкой `danger`, см. [`NamedTextField`]). Не интерактивна.
#[derive(gpui::IntoElement)]
pub struct ErrorLine {
    line: ToneLine,
}

impl ErrorLine {
    /// Строка ошибки: палитра, `id` и сообщение (оно же имя для диктора).
    pub fn new(palette: Palette, id: &'static str, message: impl Into<SharedString>) -> ErrorLine {
        ErrorLine { line: ToneLine::new(ElementId::from(id), message, palette.danger) }
    }

    /// Строка в списке: составной `id` и владеющее сообщение.
    pub fn at(palette: Palette, id: ElementId, message: impl Into<SharedString>) -> ErrorLine {
        ErrorLine { line: ToneLine::new(id, message, palette.danger) }
    }

    /// Показанный текст, если отличается от имени для диктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> ErrorLine {
        self.line = self.line.label(label);
        self
    }
}

impl RenderOnce for ErrorLine {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.line
    }
}

/// Предупреждение поля: неблокирующее замечание тоном `warning` — сохранение
/// не запрещает. Не интерактивно.
#[derive(gpui::IntoElement)]
pub struct WarningLine {
    line: ToneLine,
}

impl WarningLine {
    /// Строка предупреждения: палитра, `id` и сообщение (оно же имя для диктора).
    pub fn new(palette: Palette, id: &'static str, message: impl Into<SharedString>) -> WarningLine {
        WarningLine { line: ToneLine::new(ElementId::from(id), message, palette.warning) }
    }

    /// Строка в списке: составной `id` и владеющее сообщение.
    pub fn at(palette: Palette, id: ElementId, message: impl Into<SharedString>) -> WarningLine {
        WarningLine { line: ToneLine::new(id, message, palette.warning) }
    }

    /// Показанный текст, если отличается от имени для диктора.
    pub fn label(mut self, label: impl Into<SharedString>) -> WarningLine {
        self.line = self.line.label(label);
        self
    }
}

impl RenderOnce for WarningLine {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        self.line
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::field_border;
    use crate::palette::Accent;

    fn palette() -> Palette {
        Palette::new(false, Accent::BLUE)
    }

    /// Числа контролов — константы egui-набора (`controls_ext` там).
    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn control_numbers_match_anvil_ui() {
        assert_eq!(EVEN_TABS_H, 28.0);
        assert_eq!(EVEN_TAB_BAR_H, 3.0);
        assert_eq!(TEXT_ACTION_H, 24.0);
        assert_eq!(TONE_LINE_ICON, 14.0);
        assert_eq!(TONE_LINE_GAP, 5.0);
        assert_eq!(sizes::RADIUS_CONTROL, 6.0);
    }

    /// Стрелки равных вкладок: по кругу в обе стороны, Home/End — края,
    /// Enter/Space/Tab направлением не являются (их путь — синтезированный клик).
    #[test]
    fn even_arrows_wrap_without_disabled() {
        assert_eq!(even_target(3, 0, EvenDirection::Next), Some(1));
        assert_eq!(even_target(3, 2, EvenDirection::Next), Some(0), "→ по кругу");
        assert_eq!(even_target(3, 0, EvenDirection::Prev), Some(2), "← по кругу назад");
        assert_eq!(even_target(3, 2, EvenDirection::Prev), Some(1));
        assert_eq!(even_target(3, 2, EvenDirection::First), Some(0));
        assert_eq!(even_target(3, 0, EvenDirection::Last), Some(2));
        assert_eq!(even_target(1, 0, EvenDirection::Next), Some(0));
        assert_eq!(even_target(0, 0, EvenDirection::Next), None);
        assert_eq!(even_key_direction("right"), Some(EvenDirection::Next));
        assert_eq!(even_key_direction("down"), Some(EvenDirection::Next));
        assert_eq!(even_key_direction("left"), Some(EvenDirection::Prev));
        assert_eq!(even_key_direction("up"), Some(EvenDirection::Prev));
        assert_eq!(even_key_direction("home"), Some(EvenDirection::First));
        assert_eq!(even_key_direction("end"), Some(EvenDirection::Last));
        assert_eq!(even_key_direction("enter"), None);
        assert_eq!(even_key_direction("space"), None);
        assert_eq!(even_key_direction("tab"), None);
    }

    /// Рамка поля: ошибка старше фокуса и покоя, фокус — 2 px, покой — 1 px.
    #[test]
    fn field_border_error_wins_over_focus() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::BLUE);
            assert_eq!(field_border(&p, false, false), (1.0, p.border), "покой dark={dark}");
            assert_eq!(field_border(&p, true, false), (2.0, p.accent_text), "фокус dark={dark}");
            assert_eq!(field_border(&p, false, true), (1.0, p.danger), "ошибка dark={dark}");
            assert_eq!(field_border(&p, true, true), (1.0, p.danger), "ошибка старше фокуса dark={dark}");
        }
    }

    /// Вкладка по умолчанию показывает своё имя; подпись отдельно не выводит имя.
    #[test]
    fn even_option_label_defaults_to_name() {
        let option = EvenTabOption::new("Общие");
        assert_eq!(&*option.label, "Общие");
        assert_eq!(&*option.name, "Общие");
        let relabeled = EvenTabOption::new("Раздел настроек: Общие").label("Общие");
        assert_eq!(&*relabeled.label, "Общие");
        assert_eq!(&*relabeled.name, "Раздел настроек: Общие");
    }

    /// Текстовое действие: обычные настройки по умолчанию, цвет — токен вызывающего.
    #[test]
    fn text_action_defaults() {
        let p = palette();
        let action = TextAction::new(p, "apply", "Применить");
        assert!(!action.semibold);
        assert!(!action.disabled);
        assert_eq!(action.color, None);
        assert_eq!(&*action.label, "Применить");
        let styled =
            TextAction::new(p, "apply", "Применить").label("Применить сейчас").semibold(true).color(p.accent_text);
        assert!(styled.semibold);
        assert_eq!(styled.color, Some(p.accent_text));
        assert_eq!(&*styled.label, "Применить сейчас");
        let owned = TextAction::at(p, ElementId::named_usize("row-action", 2), "Открыть");
        assert_eq!(owned.identity.id(), ElementId::from(("row-action", 2usize)));
    }

    /// Строки тона: ошибка — danger, предупреждение — warning, подпись = сообщению.
    #[test]
    fn tone_lines_carry_their_tones() {
        let p = palette();
        let error = ErrorLine::new(p, "path-error", "Папка недоступна");
        assert_eq!(error.line.color, p.danger);
        assert_eq!(&*error.line.label, "Папка недоступна");
        assert_eq!(&*error.line.name, "Папка недоступна");
        let warning = WarningLine::new(p, "path-warn", "Папка будет создана");
        assert_eq!(warning.line.color, p.warning);
        let relabeled = ErrorLine::new(p, "path-error-2", "Ошибка: папка недоступна").label("Папка недоступна");
        assert_eq!(&*relabeled.line.name, "Ошибка: папка недоступна");
        assert_eq!(&*relabeled.line.label, "Папка недоступна");
    }
}
