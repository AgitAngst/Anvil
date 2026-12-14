//! Строки полей и подсказки клавиш: [`FieldRow`], [`KeyHints`] и
//! [`HotkeyField`] — аналоги `field_row`, `key_hints` и `hotkey_field` в
//! `anvil-ui` (`crates/anvil-ui/src/widgets.rs`). Клавиши-чипы берутся готовые
//! из [`crate::kbd`] (`KbdCombo`), кнопка «Изменить…» — та же тихая кнопка,
//! что в egui-наборе (`Kind::Ghost`).
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md`:
//!
//! - строка «ключ — значение»: подпись шириной 110 ([`sizes::FIELD_LABEL_W`] —
//!   столько нужно русскому «Готов, когда») и высотой 22, текст 13 `weak`;
//!   значение — через 8 ([`sizes::GAP_X`], так ставил `item_spacing` egui);
//! - ряд подсказок: высота не меньше 30, между группами 16, между клавишами
//!   сочетания 3, подпись 12 `weak` через 6 после клавиш (в egui —
//!   `RichText::size(12.0)`);
//! - поле сочетания: клавиши, через 7 кнопка «Изменить…» (`Ghost` 30, текст 14
//!   `weak`, под курсором `hover`/`text`), под ними статус — точка 10/4
//!   ([`Dot`](crate::text::Dot)) и текст 13: свободно — `weak`, занято — `text`;
//!   ряды разделены 6 ([`sizes::GAP_Y`]). Движения нет: компоненты статичны и
//!   кадров не просят.
//!
//! Семантика — по построению (`docs/GPUI-KIT.md` §3.1): именованный
//! конструктор принимает `id` узла и имя для диктора обязательными аргументами
//! и сам ставит роль `Label`; создать именованный компонент без имени нельзя.
//! Вариант без узла — только явный `::decorative(...)` (строка или ряд внутри
//! уже названного элемента). У [`HotkeyField`] декоративного варианта нет:
//! внутри всегда кнопка, а у кнопки имя — обязательный аргумент
//! конструктора; её фокус и остановка Tab — как у кнопки набора
//! ([`.focus`](HotkeyField::focus) + [`.on_click`](HotkeyField::on_click):
//! клик, синтезированная GPUI клавиатура и Invoke — одно ядро, ровно одно
//! срабатывание). Статус сочетания цветом не передаётся: рядом текст
//! («Свободно» / «Занято»), а имя кнопки вызывающий собирает на своём языке,
//! например через [`key_hints_name`] / [`spoken_combo`](crate::kbd::spoken_combo).
//! Палитра — обязательный аргумент конструктора: запасной темы нет.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod fields;
//! pub use fields::{FieldRow, HotkeyField, KeyHints};
//!
//! // отрисовка (palette и lang — из состояния вида программы):
//! FieldRow::new(palette, "branch-row", tr(lang, "Ветка")).child(Mono::decorative(palette, "main"))
//! KeyHints::at(palette, ElementId::from("key-hints"), key_hints_name(lang, &groups), &groups)
//! HotkeyField::new(palette, "hotkey-change", "Изменить сочетание Control + Alt + T", &["Ctrl", "Alt", "T"])
//!     .change(tr(lang, "Изменить…"))
//!     .focus(focus_hotkey.clone())
//!     .on_click(cx, |this, _, cx| this.begin_hotkey_capture(cx))
//!     .status(true, tr(lang, "Свободно"))
//! ```

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AccessibleAction, App, ClickEvent, Context, ElementId, FocusHandle, Rgba, Role, SharedString, Window, div};

use crate::a11y::{button_semantics, focus_ring};
use crate::kbd::{KbdCombo, spoken_combo};
use crate::lang::Lang;
use crate::palette::Palette;
use crate::sizes;
use crate::text::Dot;
use crate::types::Tone;
use crate::typography::{NOTE, SMALL};

/// Личность компонента: именованный узел дерева доступности или явная
/// декоративность (как в [`crate::text`]).
enum Identity {
    Named { id: ElementId, name: SharedString },
    Decorative,
}

impl Identity {
    fn named(id: ElementId, name: impl Into<SharedString>) -> Identity {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "поле без имени для диктора");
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
fn col(color: Rgba) -> gpui::Hsla {
    color.into()
}

/// Единое ядро активации кнопки [`HotkeyField`] — то же, что у кнопки набора
/// (см. шапку модуля). Обработчик ставит вызывающий через `cx.listener`.
type CoreHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

// ─── Строка «ключ — значение» ────────────────────────────────────────────────

/// Высота подписи строки поля, px: в egui-наборе подпись занимает 110×22.
const FIELD_KEY_H: f32 = 22.0;

/// Строка «ключ — значение» в карточке: «Ветка   main». Подпись шириной 110
/// ([`sizes::FIELD_LABEL_W`]), текст 13 `weak`; значение ставит вызывающий
/// `.child(...)` (в egui — замыкание `value(ui)`). Именованный вариант — узел
/// `Label` со строкой в целом; интерактивное значение называет себя само.
#[derive(IntoElement)]
pub struct FieldRow {
    identity: Identity,
    palette: Palette,
    key: SharedString,
    value: Option<gpui::AnyElement>,
}

impl FieldRow {
    /// Строка поля: палитра, `id` и имя для диктора обязательны. Подпись на
    /// экране по умолчанию совпадает с именем; другую ставят `.key(...)`.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> FieldRow {
        FieldRow::at(palette, ElementId::from(id), name)
    }

    /// Строка поля в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> FieldRow {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        FieldRow { identity, palette, key: name, value: None }
    }

    /// Декоративная строка без узла доступности (внутри уже названной
    /// карточки или строки, чьё имя уже несёт смысл).
    pub fn decorative(palette: Palette, key: impl Into<SharedString>) -> FieldRow {
        let key: SharedString = key.into();
        assert!(!key.is_empty(), "строка поля без подписи");
        FieldRow { identity: Identity::Decorative, palette, key, value: None }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора
    /// и из подписи не выводится.
    pub fn key(mut self, key: impl Into<SharedString>) -> FieldRow {
        self.key = key.into();
        self
    }

    /// Значение строки: любой элемент вызывающего (моноширинный текст, кнопка,
    /// бейдж…). Без значения строка — только подпись.
    pub fn child(mut self, value: impl IntoElement) -> FieldRow {
        self.value = Some(value.into_any_element());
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

impl RenderOnce for FieldRow {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.key.is_empty(), "строка поля без подписи");
        let palette = self.palette;
        let key =
            div().w(sizes::px(sizes::FIELD_LABEL_W)).h(sizes::px(FIELD_KEY_H)).flex_none().flex().items_center().child(
                div()
                    .flex_none()
                    .min_w(sizes::px(0.0))
                    .truncate()
                    .whitespace_nowrap()
                    .font(NOTE.font())
                    .text_size(NOTE.size_px())
                    .text_color(col(palette.weak))
                    .child(self.key.clone()),
            );
        let mut row = div().flex().flex_none().flex_row().items_center().gap(sizes::px(sizes::GAP_X)).child(key);
        if let Some(value) = self.value {
            row = row.child(value);
        }
        match &self.identity {
            Identity::Named { id, name } => {
                row.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => row.into_any_element(),
        }
    }
}

// ─── Подсказки клавиш ────────────────────────────────────────────────────────

/// Минимальная высота ряда подсказок, px (в egui-наборе `set_min_height(30.0)`).
const KEY_HINTS_MIN_H: f32 = 30.0;
/// Промежуток между группами подсказок.
const KEY_HINTS_GROUP_GAP: f32 = 16.0;
/// Промежуток между клавишами и подписью группы.
const KEY_HINTS_LABEL_GAP: f32 = 6.0;

/// Имя ряда подсказок для диктора по группам на языке `lang`: клавиши —
/// словами ([`spoken_combo`]), подпись — как передал вызывающий (уже
/// локализованная): `Enter — запустить, Control + Enter — из кода`.
/// Пустой список групп — пустая строка (именованному ряду она не подойдёт —
/// конструктор это отклонит).
pub fn key_hints_name(lang: Lang, groups: &[(&[&str], &str)]) -> String {
    groups.iter().map(|(keys, label)| format!("{} — {label}", spoken_combo(lang, keys))).collect::<Vec<_>>().join(", ")
}

/// Ряд подсказок клавиш: группы «клавиши — подпись», между группами 16 —
/// аналог `key_hints` в egui-наборе. Например:
/// `&[(&["Enter"], "запустить"), (&["Ctrl", "Enter"], "из кода")]`.
/// Клавиши внутри группы — декоративные чипы [`KbdCombo`]: диктор читает
/// именованный ряд целиком, а не по буквам.
#[derive(IntoElement)]
pub struct KeyHints {
    identity: Identity,
    palette: Palette,
    groups: Vec<(Vec<SharedString>, SharedString)>,
}

fn copy_groups(groups: &[(&[&str], &str)]) -> Vec<(Vec<SharedString>, SharedString)> {
    assert!(groups.iter().all(|(keys, _)| !keys.is_empty()), "группа подсказок без клавиш");
    assert!(groups.iter().all(|(_, label)| !label.is_empty()), "группа подсказок без подписи");
    groups
        .iter()
        .map(|(keys, label)| (keys.iter().map(|key| SharedString::from(*key)).collect(), SharedString::from(*label)))
        .collect()
}

impl KeyHints {
    /// Ряд подсказок: палитра, `id`, имя для диктора и группы обязательны.
    /// Имя собирает вызывающий — например [`key_hints_name`] на языке вида.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, groups: &[(&[&str], &str)]) -> KeyHints {
        KeyHints::at(palette, ElementId::from(id), name, groups)
    }

    /// Ряд подсказок в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, groups: &[(&[&str], &str)]) -> KeyHints {
        let identity = Identity::named(id, name);
        KeyHints { identity, palette, groups: copy_groups(groups) }
    }

    /// Декоративный ряд без узла доступности (внутри уже названного элемента,
    /// чьё имя уже включает подсказки).
    pub fn decorative(palette: Palette, groups: &[(&[&str], &str)]) -> KeyHints {
        KeyHints { identity: Identity::Decorative, palette, groups: copy_groups(groups) }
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

impl RenderOnce for KeyHints {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let mut row =
            div().min_h(sizes::px(KEY_HINTS_MIN_H)).flex().flex_none().flex_row().items_center().whitespace_nowrap();
        for (i, (keys, label)) in self.groups.iter().enumerate() {
            if i > 0 {
                row = row.child(div().w(sizes::px(KEY_HINTS_GROUP_GAP)).flex_none());
            }
            row = row
                .child(KbdCombo::decorative(palette, keys.iter().cloned()))
                .child(div().w(sizes::px(KEY_HINTS_LABEL_GAP)).flex_none())
                .child(
                    div()
                        .flex_none()
                        .font(SMALL.font())
                        .text_size(SMALL.size_px())
                        .text_color(col(palette.weak))
                        .child(label.clone()),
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

// ─── Поле сочетания клавиш ───────────────────────────────────────────────────

/// Тон точки статуса поля сочетания: свободно — успех, занято — ошибка.
fn status_tone(free: bool) -> Tone {
    if free { Tone::Success } else { Tone::Danger }
}

/// Цвет подписи статуса: свободно — `weak` (спокойная подсказка), занято —
/// `text` (нужно прочитать) — как в egui-наборе.
fn status_color(palette: &Palette, free: bool) -> Rgba {
    if free { palette.weak } else { palette.text }
}

/// Промежуток между клавишами и кнопкой «Изменить…» в поле сочетания.
const HOTKEY_BUTTON_GAP: f32 = 7.0;
/// Промежуток между точкой и подписью статуса (`item_spacing.x = 6.0` в egui).
const HOTKEY_STATUS_GAP: f32 = 6.0;
/// Боковое поле кнопки «Изменить…» — как у тихой кнопки набора (`pad = 12.0`).
const HOTKEY_BUTTON_PAD_X: f32 = 12.0;

/// Поле сочетания клавиш: клавиши, кнопка «Изменить…», под ними — свободно ли
/// сочетание — аналог `hotkey_field` в egui-наборе. В egui-наборе функция
/// возвращала ответ кнопки; здесь кнопка — настоящий узел кнопки набора с
/// обработчиком ([`.on_click`](HotkeyField::on_click)), а поле — только показ:
/// состояние (`busy`) хранит вызывающий и отражает [.status](HotkeyField::status).
#[derive(IntoElement)]
pub struct HotkeyField {
    palette: Palette,
    button_id: ElementId,
    button_name: SharedString,
    change: SharedString,
    keys: Vec<SharedString>,
    focus: Option<FocusHandle>,
    handler: Option<CoreHandler>,
    status: Option<(bool, SharedString)>,
}

impl HotkeyField {
    /// Поле сочетания: палитра, `id` кнопки, её имя для диктора и клавиши
    /// обязательны. Подпись кнопки по умолчанию совпадает с именем; другую
    /// («Изменить…») ставят [.change](HotkeyField::change). Пустые клавиши
    /// паникуют сразу, в том числе в release.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, keys: &[&str]) -> HotkeyField {
        HotkeyField::at(palette, ElementId::from(id), name, keys)
    }

    /// Поле сочетания в списке: составной `id` кнопки и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, keys: &[&str]) -> HotkeyField {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "кнопка поля сочетания без имени для диктора");
        assert!(!keys.is_empty(), "сочетание без клавиш");
        assert!(keys.iter().all(|key| !key.is_empty()), "сочетание с пустой клавишей");
        HotkeyField {
            palette,
            button_id: id,
            button_name: name.clone(),
            change: name,
            keys: keys.iter().map(|key| SharedString::from(*key)).collect(),
            focus: None,
            handler: None,
            status: None,
        }
    }

    /// Подпись кнопки на экране («Изменить…»). Имя для диктора остаётся
    /// аргументом конструктора и из подписи не выводится.
    pub fn change(mut self, change: impl Into<SharedString>) -> HotkeyField {
        self.change = change.into();
        self
    }

    /// Ручка фокуса кнопки с остановкой Tab из состояния вида
    /// ([`crate::a11y::tab_stop_handle`]) — как у кнопки набора.
    pub fn focus(mut self, focus: FocusHandle) -> HotkeyField {
        self.focus = Some(focus);
        self
    }

    /// Обработчик кнопки «Изменить…»: его зовут клик мыши, Enter/Space на
    /// сфокусированной кнопке и Invoke из дерева доступности — ровно один раз
    /// на нажатие (см. шапку модуля).
    pub fn on_click<V>(
        mut self,
        cx: &Context<V>,
        handler: impl FnMut(&mut V, &mut Window, &mut Context<V>) + 'static,
    ) -> HotkeyField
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

    /// Статус сочетания под клавишами: `(true, "Свободно — …")` — точка успеха
    /// и тихая подпись; `(false, "Занято …")` — точка ошибки и подпись `text`.
    /// Без вызова строки статуса нет вовсе (как `status: None` в egui-наборе).
    pub fn status(mut self, free: bool, text: impl Into<SharedString>) -> HotkeyField {
        self.status = Some((free, text.into()));
        self
    }

    #[allow(dead_code)]
    fn element_id(&self) -> ElementId {
        self.button_id.clone()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> SharedString {
        self.button_name.clone()
    }
}

impl RenderOnce for HotkeyField {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        debug_assert!(
            self.focus.is_some(),
            "кнопка поля сочетания без ручки фокуса: фокус хранится в состоянии вида, передайте .focus(tab_stop_handle(cx))"
        );
        assert!(!self.keys.is_empty(), "сочетание без клавиш");
        assert!(self.keys.iter().all(|key| !key.is_empty()), "сочетание с пустой клавишей");
        let palette = self.palette;

        // Тихая кнопка «Изменить…» — тот же вид, что `Button::ghost` набора
        // (высота 30, текст `weak`, под курсором `hover`/`text`), собранная
        // здесь, чтобы обработчик вызывающего дошёл до неё без нового API
        // у кнопки набора.
        let mut button = div().id(self.button_id.clone());
        button = match &self.focus {
            Some(focus) => button_semantics(button, &self.button_name, focus),
            None => button.role(Role::Button).aria_label(self.button_name.clone()),
        };
        button = button
            .h(sizes::px(sizes::CONTROL_H))
            .px(sizes::px(HOTKEY_BUTTON_PAD_X))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .rounded(sizes::px(sizes::RADIUS_CONTROL))
            .font(crate::typography::BODY.font())
            .text_size(crate::typography::BODY.size_px())
            .text_color(col(palette.weak))
            .cursor_pointer()
            .hover(move |style| style.bg(col(palette.hover)).text_color(col(palette.text)))
            .active(move |style| style.bg(col(palette.border)).text_color(col(palette.text)))
            .child(self.change.clone());
        if self.focus.is_some() {
            button = focus_ring(button, &palette);
        }
        if let Some(handler) = &self.handler {
            let on_click = Rc::clone(handler);
            let a11y_handler = Rc::clone(handler);
            button = button.on_click(move |event, window, cx| on_click(event, window, cx)).on_a11y_action(
                AccessibleAction::Click,
                move |_data, window, cx| {
                    a11y_handler(&ClickEvent::default(), window, cx);
                },
            );
        }

        let mut column = div().flex().flex_col().flex_none().items_start().gap(sizes::px(sizes::GAP_Y)).child(
            div()
                .flex()
                .flex_none()
                .flex_row()
                .items_center()
                .whitespace_nowrap()
                .child(KbdCombo::decorative(palette, self.keys.iter().cloned()))
                .child(div().w(sizes::px(HOTKEY_BUTTON_GAP)).flex_none())
                .child(button),
        );
        if let Some((free, text)) = &self.status {
            column = column.child(
                div()
                    .flex()
                    .flex_none()
                    .flex_row()
                    .items_center()
                    .gap(sizes::px(HOTKEY_STATUS_GAP))
                    .child(Dot::decorative(palette, status_tone(*free)))
                    .child(
                        div()
                            .flex_none()
                            .font(NOTE.font())
                            .text_size(NOTE.size_px())
                            .text_color(col(status_color(&palette, *free)))
                            .child(text.clone()),
                    ),
            );
        }
        column.into_any_element()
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

    /// Числа полей — таблицы набора: подпись 110×22, ряд подсказок не ниже 30,
    /// промежутки 16/6/7, кнопка 30.
    #[test]
    #[allow(clippy::assertions_on_constants)] // константы набора, утверждение именно о значениях
    fn field_numbers_match_the_kit() {
        assert_eq!(sizes::FIELD_LABEL_W, 110.0);
        assert_eq!(FIELD_KEY_H, 22.0);
        assert_eq!(KEY_HINTS_MIN_H, 30.0);
        assert_eq!(sizes::CONTROL_H, 30.0);
        assert_eq!(NOTE.size, 13.0);
        assert_eq!(SMALL.size, 12.0);
        assert_eq!(crate::typography::BODY.size, 14.0);
        assert!(!crate::typography::BODY.semibold);
    }

    /// Подпись строки и статус читаются на фонах карточки в обеих темах:
    /// подпись `weak`, свободный статус `weak`, занятый — `text`.
    #[test]
    fn field_texts_read_on_card_backgrounds() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for under in [p.bg, p.card, p.surface] {
                    assert!(contrast(p.weak, under) >= 4.5, "подпись/статус weak / {} / dark {dark}", accent.name);
                    assert!(contrast(p.text, under) >= 4.5, "занятый статус text / {} / dark {dark}", accent.name);
                }
                assert_eq!(status_color(&p, true), p.weak);
                assert_eq!(status_color(&p, false), p.text);
            }
        }
    }

    #[test]
    fn status_tone_matches_free_flag() {
        assert_eq!(status_tone(true), Tone::Success);
        assert_eq!(status_tone(false), Tone::Danger);
    }

    #[test]
    fn field_row_defaults_key_to_name() {
        let p = palette();
        let row = FieldRow::new(p, "branch-row", "Ветка");
        assert_eq!(row.element_id(), Some(ElementId::from("branch-row")));
        assert_eq!(row.accessible_name().as_deref(), Some("Ветка"));
        assert_eq!(&*row.key, "Ветка", "подпись по умолчанию — имя");
        assert!(!row.palette.dark, "палитра конструктора — переданная светлая, не запасная тёмная");
        let relabeled = FieldRow::new(p, "ready-row", "Готов, когда").key("Готов");
        assert_eq!(relabeled.accessible_name().as_deref(), Some("Готов, когда"), "имя не выводится из подписи");
        assert_eq!(&*relabeled.key, "Готов");
        let bare = FieldRow::decorative(p, "Ветка");
        assert_eq!(bare.element_id(), None);
        assert_eq!(bare.accessible_name(), None);
    }

    /// Имя ряда подсказок на обоих языках: клавиши словами, подпись вызывающего.
    #[test]
    fn key_hints_name_speaks_both_languages() {
        let ru_groups: &[(&[&str], &str)] = &[(&["Enter"], "запустить"), (&["Ctrl", "Enter"], "из кода")];
        assert_eq!(key_hints_name(Lang::Ru, ru_groups), "Enter — запустить, Control + Enter — из кода");
        let en_groups: &[(&[&str], &str)] = &[(&["Enter"], "run"), (&["Ctrl", "Enter"], "from code")];
        assert_eq!(key_hints_name(Lang::En, en_groups), "Enter — run, Control + Enter — from code");
        assert_eq!(key_hints_name(Lang::Ru, &[]), "");
    }

    #[test]
    fn key_hints_keep_groups_and_palette() {
        let p = palette();
        let hints = KeyHints::new(p, "key-hints", "Enter — запустить", &[(&["Enter"], "запустить")]);
        assert_eq!(hints.element_id(), Some(ElementId::from("key-hints")));
        assert_eq!(hints.groups.len(), 1);
        assert_eq!(hints.groups[0].0, vec![SharedString::from("Enter")]);
        assert_eq!(&*hints.groups[0].1, "запустить");
        assert!(!hints.palette.dark);
        let bare = KeyHints::decorative(p, &[(&["Ctrl", "K"], "палитра")]);
        assert_eq!(bare.element_id(), None);
        assert_eq!(bare.accessible_name(), None);
    }

    #[test]
    fn hotkey_field_defaults_change_to_name() {
        let p = palette();
        let field = HotkeyField::new(p, "hotkey-change", "Изменить сочетание", &["Ctrl", "Alt", "T"]);
        assert_eq!(field.element_id(), ElementId::from("hotkey-change"));
        assert_eq!(&*field.accessible_name(), "Изменить сочетание");
        assert_eq!(&*field.change, "Изменить сочетание", "подпись кнопки по умолчанию — имя");
        assert_eq!(field.keys.len(), 3);
        assert!(!field.palette.dark, "палитра конструктора — переданная светлая");
        assert_eq!(field.status, None);
        let ready = HotkeyField::new(p, "hotkey-change-2", "Изменить сочетание Control + T", &["Ctrl", "T"])
            .change("Изменить…")
            .status(true, "Свободно");
        assert_eq!(&*ready.accessible_name(), "Изменить сочетание Control + T", "имя не выводится из подписи");
        assert_eq!(&*ready.change, "Изменить…");
        assert_eq!(ready.status, Some((true, SharedString::from("Свободно"))));
    }

    #[test]
    #[should_panic(expected = "поле без имени для диктора")]
    fn empty_field_name_panics_in_release_too() {
        let _ = FieldRow::new(palette(), "empty-row", "");
    }

    #[test]
    #[should_panic(expected = "группа подсказок без клавиш")]
    fn empty_hint_group_panics_in_release_too() {
        let _ = KeyHints::decorative(palette(), &[(&[], "запустить")]);
    }

    #[test]
    #[should_panic(expected = "сочетание без клавиш")]
    fn empty_hotkey_panics_in_release_too() {
        let _ = HotkeyField::new(palette(), "hotkey-empty", "Изменить сочетание", &[]);
    }

    #[test]
    #[should_panic(expected = "кнопка поля сочетания без имени для диктора")]
    fn empty_hotkey_name_panics_in_release_too() {
        let _ = HotkeyField::new(palette(), "hotkey-noname", "", &["Ctrl", "T"]);
    }
}
