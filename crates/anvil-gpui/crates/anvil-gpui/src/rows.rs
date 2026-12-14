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
//! строка не знает соседей и клавишных обработчиков не ставит.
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
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AccessibleAction, AnyView, App, ClickEvent, Context, ElementId, FocusHandle, Rgba, Role, SharedString, Window, div,
};

use crate::a11y::Semantics;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::{BODY, NOTE, Role as TextRole};

/// Боковой отступ содержимого строки, px (в `anvil-ui` знак строки стоит
/// через 12 от левого края, текст имени — ещё через знак и отступ).
const PAD_X: f32 = 12.0;
/// Ширина полоски выбранной строки слева, px (`docs/STYLE.md` §9a: 3 × 28).
const BAR_W: f32 = 3.0;
/// Высота полоски выбранной строки, px (`docs/STYLE.md` §9a: 3 × 28).
const BAR_H: f32 = 28.0;
/// Скругление полоски выбранной строки, px (как `rect_filled(bar, 2, …)` в `anvil-ui`).
const BAR_RADIUS: f32 = 2.0;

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

/// Строка списка. Собирается конструктором, свойства ставятся цепочкой;
/// рендер — через [`RenderOnce`], как принято в GPUI 0.3. Компонент
/// контролируемый: выбранную строку и доступность хранит вид программы,
/// строка только просит активировать её через [`ListRow::on_click`].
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
        }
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
    label_fg: Rgba,
    secondary_fg: Rgba,
    semibold: bool,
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
            label_fg: p.faint,
            secondary_fg: p.faint,
            semibold: false,
        };
    }
    if selected {
        // Под курсором выбранная не меняется: её состояние уже показано.
        return RowStyle {
            fill: Some(p.raised),
            bar: Some(p.accent),
            label_fg: p.text,
            secondary_fg: p.weak,
            semibold: true,
        };
    }
    let fill = match state {
        State::Normal => None,
        State::Hover => Some(p.hover),
    };
    RowStyle { fill, bar: None, label_fg: p.text, secondary_fg: p.weak, semibold: false }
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
        let height = row_height(self.height);
        debug_assert!(height > 0.0, "строка {}: высота должна быть больше нуля", self.element_id());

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

        let base = resolve(&palette, selected, enabled, State::Normal);
        let label_role: TextRole = if base.semibold { TextRole::semibold(BODY.size) } else { BODY };

        // Подпись обрежется многоточием, а не перенесётся и не раздвинёт
        // строку: `min_w(0)` даёт колонкам сжиматься, подпись уступает первой.
        let mut content = div()
            .flex_1()
            .min_w(sizes::px(0.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(sizes::px(sizes::GAP_X))
            .pl(sizes::px(PAD_X))
            .pr(sizes::px(PAD_X))
            .child(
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

        element = element
            .w_full()
            .h(sizes::px(height))
            .flex()
            .flex_row()
            .items_center()
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .border_1()
            .border_color(col(TRANSPARENT))
            // Полоска выбранной строки вплотную к левому краю, как в `anvil-ui`;
            // у невыбранной место пусто и прозрачно — текст на одной вертикали.
            .child(
                div()
                    .flex_none()
                    .w(sizes::px(BAR_W))
                    .h(sizes::px(BAR_H))
                    .rounded(sizes::px(BAR_RADIUS))
                    .bg(col(base.bar.unwrap_or(TRANSPARENT))),
            )
            .child(content);

        if let Some(fill) = base.fill {
            element = element.bg(col(fill));
        }

        if enabled {
            let hover_fill = resolve(&palette, selected, true, State::Hover).fill;
            element = element
                .cursor_pointer()
                .hover(move |style| match hover_fill {
                    // У выбранной заливка та же, что в покое, — hover её не трогает.
                    Some(fill) => style.bg(col(fill)),
                    None => style,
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
}
