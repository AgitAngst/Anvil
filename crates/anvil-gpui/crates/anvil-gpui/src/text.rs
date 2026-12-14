//! Текстовые компоненты: заголовки ([`Title`], [`CardTitle`]), подпись раздела
//! ([`SectionLabel`]), пояснение ([`Note`]), моноширинный текст ([`Mono`]),
//! бейдж ([`Badge`]) и точка состояния ([`Dot`]) — аналоги `title`,
//! `card_title`, `section_label`, `note`, `mono`, `badge` и `dot` в `anvil-ui`
//! (`crates/anvil-ui/src/widgets.rs`). Клавиши здесь нет: `kbd` и `KbdCombo`
//! уже готовы в [`crate::kbd`].
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md`: заголовок
//! экрана 24 полужирным ([`typography::SCREEN_TITLE`]), диалога 17
//! ([`typography::DIALOG_TITLE`]), карточки 14.5 с значком 16 цвета `weak`
//! ([`typography::CARD_TITLE`]), пояснение 13 `weak`, моноширинный 12.5,
//! подпись раздела 11 полужирным ЗАГЛАВНЫМИ `weak`, бейдж высотой 20
//! ([`sizes::BADGE_H`]) полужирным 12, точка — коробка 10 и круг радиуса 4.
//! Тон бейджа и точки — [`Tone`], цвет ему даёт палитра (`weak` /
//! `accent_text` / `success` / `warning` / `danger`, как `Tone::color` в
//! `anvil-ui`); подложка бейджа — непрозрачная мягкая `badge_fill`, поэтому
//! контраст текста не зависит от фона под бейджем. Движения нет: компоненты
//! статичные и кадров не просят (при «меньше движения» выглядят так же).
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1 и как
//! сделано в [`crate::kbd`]: именованный конструктор принимает `id` узла и
//! имя для диктора обязательными аргументами и сам ставит роль и имя;
//! создать именованный компонент без имени нельзя. Вариант без узла — только
//! явный `::decorative(...)`: точка и бейдж внутри уже названного элемента
//! (строки списка, пункта навигации), чьё имя уже несёт смысл. Текст не
//! интерактивен: фокуса и остановки Tab у него нет и быть не должно.
//! Заголовки получают роль `Heading` и уровень (`aria_level`: экранный — 1,
//! диалоговый и карточки — 2, произвольный размер [`Title::sized`] — 2);
//! остальной текст — роль `Label`, как в `kbd`. Уровень заголовка UIA-диктору
//! GPUI 0.3 может не сообщить (ограничение платформы из `docs/GPUI-KIT.md`
//! §9) — флаг ставится всё равно, прочитать его сможет тот потребитель,
//! которому платформа уровень отдаёт.
//!
//! Подпись на экране и имя для диктора — разные вещи: подпись задаётся
//! отдельно (`.label(...)`, по умолчанию совпадает с именем), а имя собирает
//! вызывающий на своём языке. У [`SectionLabel`] подпись показывается
//! ЗАГЛАВНЫМИ (как `section_label` в egui-наборе, кириллица тоже), имя при
//! этом остаётся в исходном регистре. Палитра — обязательный аргумент
//! конструктора: значения по умолчанию и запасной темы нет, без неё
//! компонент не создаётся вовсе.
//!
//! Длинный текст: по умолчанию компоненты переносят текст, как подписи в
//! egui. `.truncate(true)` включает обрезку многоточием одной строки
//! (`min_w(0)` + `truncate()` GPUI, тот же приём, что в `switch`);
//! родителю при этом нужна ограниченная ширина. Полный текст тогда читается
//! двумя путями, и оба ставит компонент сам: наведённая подсказка
//! (штатный `tooltip` GPUI 0.3 на именованном узле, вид — всплывающий слой
//! `popup` с рамкой `border_strong`) показывает его глазам, а
//! `aria_description` узла — диктору (только если подпись отличается от
//! имени, иначе диктор прочёл бы одно и то же дважды). У декоративного
//! обрезанного текста подсказки нет: у него нет `id`, а без него GPUI
//! тултип не строит, — там полный текст несёт уже названный родитель.
//!
//! Ограничение GPUI 0.3.0: у `TextStyle` нет разрядки (letter-spacing), —
//! `docs/STYLE.md` §3.2 требует у подписи раздела 0.8
//! ([`typography::SECTION_LABEL`]) — поэтому [`SectionLabel`] рисует
//! полужирные ЗАГЛАВНЫЕ без разрядки. Подделка пробелами между буквами не
//! делается: она попала бы в текст и в имя. Значение 0.8 остаётся в
//! [`TextRole::tracking`] роли и в тестах.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod text;
//! pub use text::{Badge, CardTitle, Dot, Mono, Note, SectionLabel, Title};
//!
//! // отрисовка (palette и lang — из состояния вида программы):
//! Title::new(palette, "screen-title", tr(lang, "Проекты"))
//! CardTitle::new(palette, "card-title", tr(lang, "Сборка"), Icon::Hammer)
//! SectionLabel::new(palette, "running-title", tr(lang, "Запущено"))
//! Note::new(palette, "hint", "...").label(tr(lang, "..."))
//! Mono::new(palette, "hash", "2353af9")
//! Badge::new(palette, "ci-badge", tr(lang, "CI пройден"), Tone::Success)
//! Dot::decorative(palette, Tone::Success)
//! ```

use gpui::prelude::*;
use gpui::{AnyView, App, Context, ElementId, Rgba, Role, SharedString, Window, div};

use crate::icons::Icon;
use crate::palette::Palette;
use crate::sizes;
use crate::types::Tone;
use crate::typography::{BODY, CARD_TITLE, DIALOG_TITLE, MONO, NOTE, Role as TextRole, SCREEN_TITLE, SECTION_LABEL};

/// Личность компонента: именованный узел дерева доступности или явная
/// декоративность (как в [`crate::kbd`]).
enum Identity {
    /// Узел с ролью и именем: `id` стабилен между кадрами, имя — владеющее.
    Named { id: ElementId, name: SharedString },
    /// Декоративный: в дерево и в цикл Tab не попадает (визуально тот же).
    Decorative,
}

impl Identity {
    fn named(id: ElementId, name: impl Into<SharedString>) -> Identity {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "текст без имени для диктора");
        Identity::Named { id, name }
    }

    /// Декоративный вариант: подписи нет отдельно — это и есть текст,
    /// имени для диктора нет вовсе, и это видно в коде.
    fn decorative() -> Identity {
        Identity::Decorative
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

/// Цвет тона по палитре (как `Tone::color` в `anvil-ui`): нейтральный —
/// `weak`, акцентный — `accent_text`, дальше статусные токены.
fn tone_color(palette: &Palette, tone: Tone) -> Rgba {
    match tone {
        Tone::Neutral => palette.weak,
        Tone::Accent => palette.accent_text,
        Tone::Success => palette.success,
        Tone::Warning => palette.warning,
        Tone::Danger => palette.danger,
    }
}

/// Оформление обычного текста на готовом элементе: шрифт роли, размер, цвет,
/// при обрезке — `min_w(0)` и многоточие (приём `switch` и окна-примера).
fn finish<E>(element: E, role: TextRole, fg: Rgba, truncated: bool, shown: SharedString) -> E
where
    E: Styled + ParentElement,
{
    let mut element = element.font(role.font()).text_size(role.size_px()).text_color(col(fg));
    if truncated {
        element = element.min_w(sizes::px(0.0)).truncate();
    }
    element.child(shown)
}

/// Полный текст для `aria_description`: только при обрезке и только если
/// показанная подпись отличается от имени (иначе диктор повторит имя).
fn truncated_description(identity: &Identity, truncated: bool, shown: &SharedString) -> Option<SharedString> {
    if !truncated {
        return None;
    }
    match identity {
        Identity::Named { name, .. } if shown != name => Some(shown.clone()),
        _ => None,
    }
}

/// Полный текст для наведённой подсказки: при обрезке на именованном узле
/// (у декоративного нет `id` — без него GPUI 0.3 тултип не строит; см.
/// шапку модуля). Подпись может совпадать с именем — глазами это не дубль.
fn tip_text(identity: &Identity, truncated: bool, shown: &SharedString) -> Option<SharedString> {
    if truncated && matches!(identity, Identity::Named { .. }) { Some(shown.clone()) } else { None }
}

/// Вид подсказки полного текста: всплывающий слой набора (`popup`, рамка
/// `border_strong`, поля баннера 14×10), текст — он сам, целиком.
struct FullTextTip {
    text: SharedString,
    palette: Palette,
}

impl Render for FullTextTip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<'_, FullTextTip>) -> impl IntoElement {
        let palette = self.palette;
        div()
            .px(sizes::px(sizes::BANNER_PAD_X))
            .py(sizes::px(sizes::BANNER_PAD_Y))
            .rounded(sizes::px(sizes::RADIUS_CARD))
            .border_1()
            .border_color(col(palette.border_strong))
            .bg(col(palette.popup))
            .font(BODY.font())
            .text_size(BODY.size_px())
            .text_color(col(palette.text))
            .child(self.text.clone())
    }
}

/// Подвесить подсказку полного текста на именованный обрезанный элемент
/// (штатный `tooltip` GPUI 0.3: строитель получает `Window` и `App`,
/// вид создаётся через `cx.new`, как окно в примерах набора).
fn with_tip<E>(element: E, tip: Option<SharedString>, palette: Palette) -> E
where
    E: StatefulInteractiveElement,
{
    match tip {
        Some(text) => {
            element.tooltip(move |_window, cx| AnyView::from(cx.new(|_| FullTextTip { text: text.clone(), palette })))
        }
        None => element,
    }
}

/// Заголовок экрана — тот же `title` egui-набора с размером
/// [`typography::SCREEN_TITLE`] (24 полужирным, цвет `text`, уровень 1).
/// Диалоговый заголовок 17 — [`Title::dialog`]; произвольный размер из
/// шкалы — [`Title::sized`] (уровень 2). Роль `Heading` ставит конструктор.
#[derive(IntoElement)]
pub struct Title {
    identity: Identity,
    label: SharedString,
    palette: Palette,
    role: TextRole,
    level: usize,
    truncated: bool,
}

impl Title {
    /// Заголовок экрана: палитра, `id` узла и имя для диктора — обязательны.
    /// Подпись по умолчанию совпадает с именем; пустое имя паникует сразу,
    /// в том числе в release.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> Title {
        Title::at(palette, ElementId::from(id), name)
    }

    /// Заголовок экрана в списке: стабильный составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Title {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        Title { identity, label: name, palette, role: SCREEN_TITLE, level: 1, truncated: false }
    }

    /// Заголовок диалога, 17 полужирным, уровень 2 ([`typography::DIALOG_TITLE`]).
    pub fn dialog(palette: Palette, id: &'static str, name: &'static str) -> Title {
        Title::dialog_at(palette, ElementId::from(id), name)
    }

    /// Диалоговый заголовок в списке: составной `id` и владеющее имя.
    pub fn dialog_at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Title {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        Title { identity, label: name, palette, role: DIALOG_TITLE, level: 2, truncated: false }
    }

    /// Заголовок произвольного размера из шкалы набора (как
    /// `title(ui, text, size)` в egui): полужирный, уровень 2. Размер —
    /// не «почти такой же», а из [`crate::typography`]. Неположительный или
    /// неконечный паникует сразу, в том числе в release.
    pub fn sized(palette: Palette, id: &'static str, name: &'static str, size: f32) -> Title {
        Title::sized_at(palette, ElementId::from(id), name, size)
    }

    /// Заголовок произвольного размера в списке.
    pub fn sized_at(palette: Palette, id: ElementId, name: impl Into<SharedString>, size: f32) -> Title {
        assert!(size > 0.0 && size.is_finite(), "заголовок с размером {size}");
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        Title { identity, label: name, palette, role: TextRole::semibold(size), level: 2, truncated: false }
    }

    /// Заголовок без узла доступности: явная пометка для заголовка внутри
    /// уже названного элемента. Размер только экранный (24).
    pub fn decorative(palette: Palette, label: impl Into<SharedString>) -> Title {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "заголовок без подписи");
        Title { identity: Identity::decorative(), label, palette, role: SCREEN_TITLE, level: 1, truncated: false }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора
    /// и из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> Title {
        self.label = label.into();
        self
    }

    /// Обрезать длинную подпись многоточием одной строкой; полная подпись
    /// при этом уходит в `aria_description` (см. шапку модуля).
    pub fn truncate(mut self, truncated: bool) -> Title {
        self.truncated = truncated;
        self
    }

    #[allow(dead_code)] // читают тесты; рендер идёт через поля напрямую
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }

    #[allow(dead_code)]
    fn description(&self) -> Option<SharedString> {
        truncated_description(&self.identity, self.truncated, &self.label)
    }
}

impl RenderOnce for Title {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.label.is_empty(), "заголовок без подписи");
        let palette = self.palette;
        let shown = self.label.clone();
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "заголовок без имени для диктора");
                let mut element =
                    div().id(id.clone()).role(Role::Heading).aria_level(self.level).aria_label(name.clone());
                if let Some(description) = self.description() {
                    element = element.aria_description(description);
                }
                let tip = tip_text(&self.identity, self.truncated, &shown);
                with_tip(finish(element, self.role, palette.text, self.truncated, shown), tip, palette)
                    .into_any_element()
            }
            Identity::Decorative => finish(div(), self.role, palette.text, self.truncated, shown).into_any_element(),
        }
    }
}

/// Заголовок карточки: значок 16 цвета `weak` и полужирная подпись 14.5, как
/// `card_title` в egui-наборе (промежуток значок–подпись —
/// [`sizes::GAP_X`], столько же вносил `item_spacing` egui по умолчанию).
/// Отступ снизу в egui (`add_space(6)`) сюда не встроен: в GPUI промежуток
/// между элементами задаёт родитель ([`sizes::GAP_Y`]).
#[derive(IntoElement)]
pub struct CardTitle {
    identity: Identity,
    label: SharedString,
    palette: Palette,
    icon: Icon,
    truncated: bool,
}

impl CardTitle {
    /// Заголовок карточки: палитра, `id`, имя для диктора и значок обязательны.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, icon: Icon) -> CardTitle {
        CardTitle::at(palette, ElementId::from(id), name, icon)
    }

    /// Заголовок карточки в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, icon: Icon) -> CardTitle {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        CardTitle { identity, label: name, palette, icon, truncated: false }
    }

    /// Заголовок карточки без узла доступности (внутри уже названного).
    pub fn decorative(palette: Palette, icon: Icon, label: impl Into<SharedString>) -> CardTitle {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "заголовок карточки без подписи");
        CardTitle { identity: Identity::decorative(), label, palette, icon, truncated: false }
    }

    /// Подпись на экране; имя из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> CardTitle {
        self.label = label.into();
        self
    }

    /// Обрезать длинную подпись многоточием (значок при этом не режется).
    pub fn truncate(mut self, truncated: bool) -> CardTitle {
        self.truncated = truncated;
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

    #[allow(dead_code)]
    fn description(&self) -> Option<SharedString> {
        truncated_description(&self.identity, self.truncated, &self.label)
    }
}

impl RenderOnce for CardTitle {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.label.is_empty(), "заголовок карточки без подписи");
        let palette = self.palette;
        let icon = self.icon.element(sizes::px(sizes::ICON_IN_CONTROL), col(palette.weak));
        let mut text = div().min_w(sizes::px(0.0));
        if self.truncated {
            text = text.truncate();
        }
        let text = text
            .font(CARD_TITLE.font())
            .text_size(CARD_TITLE.size_px())
            .text_color(col(palette.text))
            .child(self.label.clone());
        let row = div().flex().flex_row().items_center().gap(sizes::px(sizes::GAP_X)).child(icon).child(text);
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "заголовок карточки без имени для диктора");
                let mut element = row.id(id.clone()).role(Role::Heading).aria_level(2).aria_label(name.clone());
                if let Some(description) = self.description() {
                    element = element.aria_description(description);
                }
                let tip = tip_text(&self.identity, self.truncated, &self.label);
                with_tip(element, tip, palette).into_any_element()
            }
            Identity::Decorative => row.into_any_element(),
        }
    }
}

/// Подпись раздела: мелко, ЗАГЛАВНЫМИ, полужирным, `weak` — как
/// `section_label` в egui-наборе. Роль разрядки 0.8 в GPUI 0.3.0 отрисовать
/// нечем (см. шапку модуля) — подпись идёт без неё, это ограничение
/// платформы, а не молчаливое изменение числа.
#[derive(IntoElement)]
pub struct SectionLabel {
    identity: Identity,
    label: SharedString,
    palette: Palette,
    truncated: bool,
}

impl SectionLabel {
    /// Подпись раздела: палитра, `id` и имя для диктора обязательны. Имя
    /// остаётся в исходном регистре, ЗАГЛАВНЫМИ показывается подпись.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> SectionLabel {
        SectionLabel::at(palette, ElementId::from(id), name)
    }

    /// Подпись раздела в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> SectionLabel {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        SectionLabel { identity, label: name, palette, truncated: false }
    }

    /// Подпись раздела без узла доступности (внутри уже названного).
    pub fn decorative(palette: Palette, label: impl Into<SharedString>) -> SectionLabel {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "подпись раздела без подписи");
        SectionLabel { identity: Identity::decorative(), label, palette, truncated: false }
    }

    /// Подпись на экране (покажется ЗАГЛАВНЫМИ). Имя не выводится из подписи.
    pub fn label(mut self, label: impl Into<SharedString>) -> SectionLabel {
        self.label = label.into();
        self
    }

    /// Обрезать длинную подпись многоточием.
    pub fn truncate(mut self, truncated: bool) -> SectionLabel {
        self.truncated = truncated;
        self
    }

    /// Подпись как её видит экран: ЗАГЛАВНЫМИ, в том числе кириллица.
    #[allow(dead_code)] // тот же путь, что в рендере; читают тесты
    fn shown(&self) -> SharedString {
        SharedString::from(self.label.to_uppercase())
    }

    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        self.identity.element_id()
    }

    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        self.identity.accessible_name()
    }

    #[allow(dead_code)]
    fn description(&self) -> Option<SharedString> {
        let shown = self.shown();
        truncated_description(&self.identity, self.truncated, &shown)
    }
}

impl RenderOnce for SectionLabel {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.label.is_empty(), "подпись раздела без подписи");
        let palette = self.palette;
        let shown = self.shown();
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "подпись раздела без имени для диктора");
                let mut element = div().id(id.clone()).role(Role::Label).aria_label(name.clone());
                if let Some(description) = self.description() {
                    element = element.aria_description(description);
                }
                let tip = tip_text(&self.identity, self.truncated, &shown);
                with_tip(finish(element, SECTION_LABEL, palette.weak, self.truncated, shown), tip, palette)
                    .into_any_element()
            }
            Identity::Decorative => {
                finish(div(), SECTION_LABEL, palette.weak, self.truncated, shown).into_any_element()
            }
        }
    }
}

/// Пояснение с переносом: 13 обычным `weak` ([`typography::NOTE`]), как
/// `note` в egui-наборе («Второстепенный текст с переносом»).
#[derive(IntoElement)]
pub struct Note {
    identity: Identity,
    label: SharedString,
    palette: Palette,
    truncated: bool,
}

impl Note {
    /// Пояснение: палитра, `id` и имя для диктора обязательны.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> Note {
        Note::at(palette, ElementId::from(id), name)
    }

    /// Пояснение в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Note {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        Note { identity, label: name, palette, truncated: false }
    }

    /// Пояснение без узла доступности (внутри уже названного элемента).
    pub fn decorative(palette: Palette, label: impl Into<SharedString>) -> Note {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "пояснение без подписи");
        Note { identity: Identity::decorative(), label, palette, truncated: false }
    }

    /// Подпись на экране; имя из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> Note {
        self.label = label.into();
        self
    }

    /// Обрезать длинную подпись многоточием вместо переноса.
    pub fn truncate(mut self, truncated: bool) -> Note {
        self.truncated = truncated;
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

    #[allow(dead_code)]
    fn description(&self) -> Option<SharedString> {
        truncated_description(&self.identity, self.truncated, &self.label)
    }
}

impl RenderOnce for Note {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.label.is_empty(), "пояснение без подписи");
        let palette = self.palette;
        let shown = self.label.clone();
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "пояснение без имени для диктора");
                let mut element = div().id(id.clone()).role(Role::Label).aria_label(name.clone());
                if let Some(description) = self.description() {
                    element = element.aria_description(description);
                }
                let tip = tip_text(&self.identity, self.truncated, &shown);
                with_tip(finish(element, NOTE, palette.weak, self.truncated, shown), tip, palette).into_any_element()
            }
            Identity::Decorative => finish(div(), NOTE, palette.weak, self.truncated, shown).into_any_element(),
        }
    }
}

/// Моноширинный текст: хеши, пути, версии, команды — 12.5
/// ([`typography::MONO`]), как `mono` в egui-наборе. Цвет по умолчанию —
/// `weak`; другой токен палитры — `.color(...)` (как `Option<Color32>` у
/// egui-варианта, но только токен [`Palette`], а не произвольный цвет).
#[derive(IntoElement)]
pub struct Mono {
    identity: Identity,
    label: SharedString,
    palette: Palette,
    fg: Rgba,
    truncated: bool,
}

impl Mono {
    /// Моноширинный текст: палитра, `id` и имя для диктора обязательны.
    /// Подпись по умолчанию — имя, цвет — `weak`.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> Mono {
        Mono::at(palette, ElementId::from(id), name)
    }

    /// Моноширинный текст в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Mono {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        let fg = palette.weak;
        Mono { identity, label: name, palette, fg, truncated: false }
    }

    /// Моноширинный текст без узла доступности (внутри уже названного).
    pub fn decorative(palette: Palette, label: impl Into<SharedString>) -> Mono {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "моноширинный текст без подписи");
        let fg = palette.weak;
        Mono { identity: Identity::decorative(), label, palette, fg, truncated: false }
    }

    /// Подпись на экране; имя из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> Mono {
        self.label = label.into();
        self
    }

    /// Цвет текста — токен переданной палитры (по умолчанию `weak`).
    pub fn color(mut self, fg: Rgba) -> Mono {
        self.fg = fg;
        self
    }

    /// Обрезать длинную подпись многоточием (типично для путей в строках).
    pub fn truncate(mut self, truncated: bool) -> Mono {
        self.truncated = truncated;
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

    #[allow(dead_code)]
    fn description(&self) -> Option<SharedString> {
        truncated_description(&self.identity, self.truncated, &self.label)
    }
}

impl RenderOnce for Mono {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.label.is_empty(), "моноширинный текст без подписи");
        let palette = self.palette;
        let fg = self.fg;
        let shown = self.label.clone();
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "моноширинный текст без имени для диктора");
                let mut element = div().id(id.clone()).role(Role::Label).aria_label(name.clone());
                if let Some(description) = self.description() {
                    element = element.aria_description(description);
                }
                let tip = tip_text(&self.identity, self.truncated, &shown);
                with_tip(finish(element, MONO, fg, self.truncated, shown), tip, palette).into_any_element()
            }
            Identity::Decorative => finish(div(), MONO, fg, self.truncated, shown).into_any_element(),
        }
    }
}

/// Текст бейджа: полужирный 12 (бейджи — одно из разрешённых мест
/// полужирного, `docs/STYLE.md` §3.2; в egui — `semibold(12.0)`).
const BADGE_TEXT: TextRole = TextRole::semibold(12.0);
/// Боковое поле бейджа, px: ширина в egui-наборе — текст + 14.
const BADGE_PAD_X: f32 = 7.0;

/// Бейдж-пилюля: «CI пройден», «+4», версия — короткое состояние рядом с
/// названием одним-двумя словами, как `badge` в egui-наборе. Высота 20
/// ([`sizes::BADGE_H`]), радиус — половина высоты (пилюля), подложка
/// непрозрачная мягкая (`badge_fill` тона), текст — полный тон.
#[derive(IntoElement)]
pub struct Badge {
    identity: Identity,
    label: SharedString,
    palette: Palette,
    tone: Tone,
}

impl Badge {
    /// Бейдж: палитра, `id`, имя для диктора и тон обязательны. Смысл тона
    /// цветом не передаётся: рядом должен быть текст — сам бейдж и есть
    /// текст, а тон лишь его красит.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, tone: Tone) -> Badge {
        Badge::at(palette, ElementId::from(id), name, tone)
    }

    /// Бейдж в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, tone: Tone) -> Badge {
        let name: SharedString = name.into();
        let identity = Identity::named(id, name.clone());
        Badge { identity, label: name, palette, tone }
    }

    /// Бейдж без узла доступности: счётчик внутри уже названной строки
    /// (например, строки навигации), чьё имя смысл уже несёт.
    pub fn decorative(palette: Palette, tone: Tone, label: impl Into<SharedString>) -> Badge {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "бейдж без подписи");
        Badge { identity: Identity::decorative(), label, palette, tone }
    }

    /// Подпись на экране; имя из подписи не выводится.
    pub fn label(mut self, label: impl Into<SharedString>) -> Badge {
        self.label = label.into();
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

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.label.is_empty(), "бейдж без подписи");
        let palette = self.palette;
        let fg = tone_color(&palette, self.tone);
        let pill = div()
            .h(sizes::px(sizes::BADGE_H))
            .px(sizes::px(BADGE_PAD_X))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .whitespace_nowrap()
            .rounded(sizes::px(sizes::BADGE_H / 2.0))
            .bg(col(palette.badge_fill(fg)))
            .font(BADGE_TEXT.font())
            .text_size(BADGE_TEXT.size_px())
            .text_color(col(fg))
            .child(self.label.clone());
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "бейдж без имени для диктора");
                pill.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => pill.into_any_element(),
        }
    }
}

/// Коробка точки, px (в egui-наборе точка занимает 10×10).
const DOT_BOX: f32 = 10.0;
/// Радиус круга точки, px (в egui-наборе — `circle_filled(..., 4.0, ...)`).
const DOT_RADIUS: f32 = 4.0;

/// Точка состояния тоном, как `dot` в egui-наборе: «состояние прочитано»,
/// запущено, упало. Цвет — не единственный носитель смысла (`docs/STYLE.md`
/// §2.3): именованная точка обязана иметь имя для диктора («Запущено»),
/// а декоративная уместна только рядом с видимым текстом состояния.
#[derive(IntoElement)]
pub struct Dot {
    identity: Identity,
    palette: Palette,
    tone: Tone,
}

impl Dot {
    /// Точка с именем для диктора: палитра, `id`, имя и тон обязательны.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, tone: Tone) -> Dot {
        Dot::at(palette, ElementId::from(id), name, tone)
    }

    /// Точка в списке: составной `id` и владеющее имя.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>, tone: Tone) -> Dot {
        let identity = Identity::named(id, name);
        Dot { identity, palette, tone }
    }

    /// Точка без узла доступности: рядом с ней — видимый текст состояния
    /// или уже названный родительский элемент.
    pub fn decorative(palette: Palette, tone: Tone) -> Dot {
        Dot { identity: Identity::decorative(), palette, tone }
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

impl RenderOnce for Dot {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let palette = self.palette;
        let mark =
            div().w(sizes::px(DOT_BOX)).h(sizes::px(DOT_BOX)).flex().flex_none().items_center().justify_center().child(
                div()
                    .w(sizes::px(DOT_RADIUS * 2.0))
                    .h(sizes::px(DOT_RADIUS * 2.0))
                    .flex_none()
                    .rounded(sizes::px(DOT_RADIUS))
                    .bg(col(tone_color(&palette, self.tone))),
            );
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "точка без имени для диктора");
                mark.id(id.clone()).role(Role::Label).aria_label(name.clone()).into_any_element()
            }
            Identity::Decorative => mark.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Accent;
    use crate::typography::FONT_MONO;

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

    /// Размеры и роли — числа таблиц `STYLE.md` §3.2 и `widgets.rs` egui-набора.
    #[test]
    #[allow(clippy::assertions_on_constants)] // константы набора, утверждение именно о значениях
    fn roles_match_the_kit_scale() {
        assert_eq!(SCREEN_TITLE.size, 24.0);
        assert_eq!(DIALOG_TITLE.size, 17.0);
        assert_eq!(CARD_TITLE.size, 14.5);
        assert!(SCREEN_TITLE.semibold && DIALOG_TITLE.semibold && CARD_TITLE.semibold);
        assert_eq!(NOTE.size, 13.0);
        assert!(!NOTE.semibold);
        assert_eq!(MONO.size, 12.5);
        assert_eq!(MONO.family, FONT_MONO);
        assert_eq!(SECTION_LABEL.size, 11.0);
        assert!(SECTION_LABEL.semibold);
        assert_eq!(SECTION_LABEL.tracking, 0.8, "разрядка зафиксирована в роли, хотя GPUI 0.3 её не рисует");
        assert_eq!(BADGE_TEXT.size, 12.0);
        assert!(BADGE_TEXT.semibold, "бейдж — полужирным, как в egui-наборе");
        assert_eq!(sizes::BADGE_H, 20.0);
        assert_eq!(BADGE_PAD_X, 7.0);
        assert_eq!(sizes::ICON_IN_CONTROL, 16.0);
        assert_eq!(sizes::GAP_X, 8.0);
        assert_eq!(DOT_BOX, 10.0);
        assert_eq!(DOT_RADIUS, 4.0);
    }

    /// Цвета ролей на своих фонах обеих тем и всех акцентов: заголовок —
    /// `text`, пояснение/подпись/моно — `weak` (пары палитры, 4.5:1).
    #[test]
    fn role_texts_read_on_resting_backgrounds() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for under in [p.bg, p.card, p.surface] {
                    assert!(contrast(p.text, under) >= 4.5, "заголовок / {} / dark {dark}", accent.name);
                    assert!(contrast(p.weak, under) >= 4.5, "пояснение и моно / {} / dark {dark}", accent.name);
                }
            }
        }
    }

    /// Тон красит тем же токеном, что `Tone::color` в egui-наборе.
    #[test]
    fn tone_colors_match_anvil_ui() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::default());
            assert_eq!(tone_color(&p, Tone::Neutral), p.weak);
            assert_eq!(tone_color(&p, Tone::Accent), p.accent_text);
            assert_eq!(tone_color(&p, Tone::Success), p.success);
            assert_eq!(tone_color(&p, Tone::Warning), p.warning);
            assert_eq!(tone_color(&p, Tone::Danger), p.danger);
        }
    }

    /// Текст бейджа на своей непрозрачной подложке держит 4.5:1 для любого
    /// тона, темы и акцента — контраст не зависит от фона под бейджем.
    #[test]
    fn badge_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                    let fg = tone_color(&p, tone);
                    let fill = p.badge_fill(fg);
                    assert_eq!(fill.a, 1.0, "подложка бейджа непрозрачна");
                    let ratio = contrast(fg, fill);
                    assert!(ratio >= 4.5, "бейдж {tone:?} / {} / dark {dark}: {ratio:.2}:1", accent.name);
                }
            }
        }
    }

    /// Точка — графика состояния: не меньше 3:1 к фонам покоя (WCAG для
    /// нетекстовых элементов), во всех темах и акцентах.
    #[test]
    fn dot_reads_on_resting_backgrounds() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                for tone in [Tone::Neutral, Tone::Accent, Tone::Success, Tone::Warning, Tone::Danger] {
                    let fg = tone_color(&p, tone);
                    for under in [p.bg, p.card, p.surface] {
                        let ratio = contrast(fg, under);
                        assert!(ratio >= 3.0, "точка {tone:?} / {} / dark {dark}: {ratio:.2}:1", accent.name);
                    }
                }
            }
        }
    }

    #[test]
    fn constructor_defaults_label_to_name_and_keeps_palette() {
        let title = Title::new(palette(), "screen-title", "Проекты");
        assert_eq!(title.element_id(), Some(ElementId::from("screen-title")));
        assert_eq!(title.accessible_name().as_deref(), Some("Проекты"));
        assert_eq!(&*title.label, "Проекты");
        assert_eq!(title.role, SCREEN_TITLE);
        assert_eq!(title.level, 1);
        assert!(!title.palette.dark, "палитра конструктора — переданная светлая, не запасная тёмная");

        let relabeled = Title::new(palette(), "screen-title-2", "Все проекты").label("Проекты");
        assert_eq!(relabeled.accessible_name().as_deref(), Some("Все проекты"), "имя не выводится из подписи");
        assert_eq!(&*relabeled.label, "Проекты");

        let dialog = Title::dialog(palette(), "dialog-title", "Выпустить?");
        assert_eq!(dialog.role, DIALOG_TITLE);
        assert_eq!(dialog.level, 2);

        let sized = Title::sized(palette(), "custom-title", "Раздел", 17.0);
        assert_eq!(sized.role, TextRole::semibold(17.0));
        assert_eq!(sized.level, 2);
        assert!(!sized.truncated);
    }

    #[test]
    #[should_panic(expected = "текст без имени для диктора")]
    fn empty_name_panics_in_release_too() {
        let _ = Note::new(palette(), "empty-note", "");
    }

    #[test]
    #[should_panic(expected = "бейдж без подписи")]
    fn empty_badge_label_panics_in_release_too() {
        let _ = Badge::decorative(palette(), Tone::Success, "");
    }

    #[test]
    #[should_panic(expected = "текст без имени для диктора")]
    fn empty_dot_name_panics_in_release_too() {
        let _ = Dot::new(palette(), "empty-dot", "", Tone::Warning);
    }

    #[test]
    #[should_panic(expected = "заголовок с размером")]
    fn non_positive_title_size_panics_in_release_too() {
        let _ = Title::sized(palette(), "bad-title", "Заголовок", 0.0);
    }

    #[test]
    fn list_items_get_stable_distinct_ids() {
        let first = Note::at(palette(), ElementId::named_usize("hint", 0), "Первая подсказка");
        let second = Note::at(palette(), ElementId::named_usize("hint", 1), "Вторая подсказка");
        let rebuilt = Note::at(palette(), ElementId::named_usize("hint", 0), "Первая подсказка");
        assert_ne!(first.element_id(), second.element_id());
        assert_eq!(first.element_id(), rebuilt.element_id());
        assert_eq!(first.element_id(), Some(ElementId::from(("hint", 0usize))));
    }

    #[test]
    fn owned_name_needs_no_leak() {
        // Имя собрано в format! и исходная строка уронена до проверок: компонент
        // держит владеющую копию, утечка не нужна и недоступна из API.
        let mono = {
            let dynamic = format!("код {}", "2353af9");
            Mono::at(palette(), ElementId::named_usize("hash", 3), dynamic)
        };
        assert_eq!(mono.accessible_name().as_deref(), Some("код 2353af9"));
        assert_eq!(&*mono.label, "код 2353af9", "подпись по умолчанию — то же имя");
    }

    /// Подпись раздела — ЗАГЛАВНЫМИ на обоих языках, имя для диктора при
    /// этом остаётся в исходном регистре.
    #[test]
    fn section_label_shows_uppercase_but_names_original_case() {
        let ru = SectionLabel::new(palette(), "running-ru", "запущено");
        assert_eq!(&*ru.shown(), "ЗАПУЩЕНО");
        assert_eq!(ru.accessible_name().as_deref(), Some("запущено"));

        let en = SectionLabel::new(palette(), "running-en", "Running now");
        assert_eq!(&*en.shown(), "RUNNING NOW");
        assert_eq!(en.accessible_name().as_deref(), Some("Running now"));

        let relabeled = SectionLabel::new(palette(), "running-2", "Запущено").label("Службы");
        assert_eq!(&*relabeled.shown(), "СЛУЖБЫ");
        assert_eq!(relabeled.accessible_name().as_deref(), Some("Запущено"));
    }

    #[test]
    fn mono_defaults_to_weak_and_takes_palette_token() {
        let p = palette();
        let mono = Mono::new(p, "version", "0.4.0");
        assert_eq!(mono.fg, p.weak);
        let strong = Mono::new(p, "path", "E:/проект").color(p.text).label("проект/main.rs");
        assert_eq!(strong.fg, p.text, "цвет — токен той же палитры");
        assert_eq!(strong.accessible_name().as_deref(), Some("E:/проект"), "имя не выводится из подписи");
    }

    #[test]
    fn card_title_keeps_icon_and_name() {
        let card = CardTitle::new(palette(), "build-card", "Сборка", Icon::Hammer).label("Сборка проекта");
        assert_eq!(card.element_id(), Some(ElementId::from("build-card")));
        assert_eq!(card.accessible_name().as_deref(), Some("Сборка"));
        assert_eq!(&*card.label, "Сборка проекта");
        assert_eq!(card.icon, Icon::Hammer);
        assert!(!card.palette.dark);
    }

    /// Описание для обрезки: только с флагом и только когда подпись — не имя.
    #[test]
    fn truncated_description_only_when_shown_differs_from_name() {
        let plain = Note::new(palette(), "hint-plain", "Длинная подсказка про сборку");
        assert_eq!(plain.description(), None);

        let truncated_same = Note::new(palette(), "hint-same", "Длинная подсказка").truncate(true);
        assert!(truncated_same.truncated);
        assert_eq!(truncated_same.description(), None, "подпись совпадает с именем — дубля нет");

        let truncated_diff =
            Note::new(palette(), "hint-diff", "Подсказка").label("Полная длинная подсказка").truncate(true);
        assert_eq!(truncated_diff.description().as_deref(), Some("Полная длинная подсказка"));

        let deco = Note::decorative(palette(), "Декоративная").truncate(true);
        assert_eq!(deco.description(), None, "у декоративного узла нет");
        assert_eq!(tip_text(&deco.identity, deco.truncated, &deco.label), None, "подсказке нужен id узла");

        let section = SectionLabel::new(palette(), "sec", "Запущено").truncate(true);
        assert_eq!(section.description().as_deref(), Some("ЗАПУЩЕНО"), "полный текст — показанный, ЗАГЛАВНЫМИ");

        // Подсказка глазам: при обрезке на именованном узле — всегда, даже
        // когда подпись совпадает с именем (в отличие от описания диктору).
        assert_eq!(tip_text(&plain.identity, plain.truncated, &plain.label), None);
        assert_eq!(
            tip_text(&truncated_same.identity, truncated_same.truncated, &truncated_same.label).as_deref(),
            Some("Длинная подсказка")
        );
        assert_eq!(
            tip_text(&truncated_diff.identity, truncated_diff.truncated, &truncated_diff.label).as_deref(),
            Some("Полная длинная подсказка")
        );
    }

    #[test]
    fn decorative_components_have_no_node() {
        let title = Title::decorative(palette(), "Внутри названного");
        assert_eq!(title.element_id(), None);
        assert_eq!(title.accessible_name(), None);
        assert!(!title.palette.dark);

        let badge = Badge::decorative(palette(), Tone::Accent, "+4");
        assert_eq!(badge.element_id(), None);
        assert_eq!(badge.accessible_name(), None);
        assert_eq!(badge.tone, Tone::Accent);
        assert_eq!(&*badge.label, "+4");

        let dot = Dot::decorative(palette(), Tone::Danger);
        assert_eq!(dot.element_id(), None);
        assert_eq!(dot.accessible_name(), None);
        assert_eq!(dot.tone, Tone::Danger);
        assert!(!dot.palette.dark);
    }

    #[test]
    fn named_badge_and_dot_keep_tone_and_name() {
        let badge = Badge::new(palette(), "ci-badge", "CI пройден", Tone::Success);
        assert_eq!(badge.element_id(), Some(ElementId::from("ci-badge")));
        assert_eq!(badge.accessible_name().as_deref(), Some("CI пройден"));
        assert_eq!(badge.tone, Tone::Success);

        let dot = Dot::new(palette(), "state-dot", "Запущено", Tone::Success);
        assert_eq!(dot.element_id(), Some(ElementId::from("state-dot")));
        assert_eq!(dot.accessible_name().as_deref(), Some("Запущено"));
        assert_eq!(dot.tone, Tone::Success);
    }
}
