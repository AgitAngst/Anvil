//! Клавиши и сочетания клавиш: чип одной клавиши ([`Kbd`]) и ряд чипов
//! сочетания ([`KbdCombo`]) — показ в подсказках, меню и поле поиска, как
//! `kbd` и `key_hints` в `anvil-ui` (`crates/anvil-ui/src/widgets.rs`).
//!
//! Числа и цвета — те же, что в egui-наборе и в `docs/STYLE.md`: высота 19
//! ([`sizes::KBD_H`]), радиус 4 ([`sizes::RADIUS_SMALL`]), фон `raised`,
//! рамка 1 px `border`, текст моноширинным 11.5 цвета `weak`, поля по бокам
//! 5 px (ширина — по подписи). Между клавишами сочетания — 3 px, как в
//! `key_hints`/`hotkey_field`. Движения нет: компонент статичный и кадров
//! не просит.
//!
//! Семантика — по построению, как требует `docs/GPUI-KIT.md` §3.1: именованный
//! конструктор принимает `id` узла и имя для диктора обязательными аргументами
//! и сам ставит роль [`Role::Label`] и имя; создать именованный чип без имени
//! нельзя. Вариант без узла — только явный [`Kbd::decorative`] /
//! [`KbdCombo::decorative`] (чип внутри уже названного элемента, например
//! пункта меню, чьё имя уже включает сочетание). Клавиша не интерактивна:
//! фокуса и остановки Tab у неё нет и быть не должно.
//!
//! Подпись на экране и имя для диктора — разные вещи: подпись задаётся
//! отдельно (`.label(...)`, по умолчанию — имя), а имя собирает вызывающий
//! на своём языке, например готовыми [`spoken_combo`] / [`spoken_key`]
//! (RU/EN: `Ctrl` → «Control», `Space` → «Пробел», стрелки — словами).
//! Кириллическая подпись (`К`, «Пробел») проходит как есть: моноширинная
//! роль несёт fallback-цепочку с кириллицей (`typography::FONT_MONO_FALLBACKS`).
//! Палитра — обязательный аргумент конструктора: значения по умолчанию и
//! запасной темы нет, без неё чип не создаётся вовсе.
//!
//! Подключение (делает интегратор, не этот модуль):
//!
//! ```text
//! // в lib.rs набора:
//! pub mod kbd;
//! pub use kbd::{Kbd, KbdCombo};
//!
//! // отрисовка (palette и lang — из состояния вида программы):
//! Kbd::new(palette, "save-key", tr(lang, "Сохранить")).label("Ctrl+S")
//! KbdCombo::spoken(lang, palette, "save-keys", &["Ctrl", "S"])
//! ```

use gpui::prelude::*;
use gpui::{App, ElementId, Role, SharedString, Window, div};

use crate::lang::Lang;
use crate::palette::Palette;
use crate::sizes;
use crate::typography::Role as TextRole;

/// Боковое поле чипа, px: ширина чипа в egui-наборе — текст + 10.
const PAD_X: f32 = 5.0;
/// Промежуток между клавишами сочетания, px (как в `key_hints`).
const GAP: f32 = 3.0;
/// Текст клавиши: моноширинный 11.5, как `FontId::monospace(11.5)` в egui-наборе.
const TEXT: TextRole = TextRole::mono(11.5);

/// Личность чипа: именованный узел дерева доступности или явная декоративность.
enum Identity {
    /// Узел с ролью и именем: `id` стабилен между кадрами, имя — владеющее,
    /// поэтому списки собирают его `format!` без утечек.
    Named { id: ElementId, name: SharedString },
    /// Декоративный чип: в дерево и в цикл Tab не попадает (визуально тот же).
    Decorative,
}

/// Чип одной клавиши. Собирается конструктором вида и рендерится через
/// [`RenderOnce`]; палитра — обязательный аргумент конструктора, чип
/// пересобирается каждый кадр вместе с темой.
#[derive(IntoElement)]
pub struct Kbd {
    identity: Identity,
    label: SharedString,
    palette: Palette,
}

impl Kbd {
    /// Одна клавиша: палитра, `id` узла и имя для диктора — обязательны.
    /// Подпись на экране по умолчанию совпадает с именем; другую ставят
    /// `.label(...)`. Пустое имя паникует сразу, в том числе в release.
    pub fn new(palette: Palette, id: &'static str, name: &'static str) -> Kbd {
        Kbd::at(palette, ElementId::from(id), name)
    }

    /// Клавиша в списке: стабильный составной `id`
    /// ([`ElementId::named_usize`] по индексу или из строки-ключа) и владеющее
    /// имя — `String` из `format!` или [`SharedString`] как есть.
    pub fn at(palette: Palette, id: ElementId, name: impl Into<SharedString>) -> Kbd {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "клавиша без имени для диктора");
        Kbd { identity: Identity::Named { id, name: name.clone() }, label: name, palette }
    }

    /// Декоративная клавиша без узла доступности: явная пометка для чипа
    /// внутри уже названного элемента. Имени и `id` нет — и это видно в коде.
    pub fn decorative(palette: Palette, label: impl Into<SharedString>) -> Kbd {
        let label: SharedString = label.into();
        assert!(!label.is_empty(), "клавиша без подписи");
        Kbd { identity: Identity::Decorative, label, palette }
    }

    /// Подпись на экране. Имя для диктора остаётся аргументом конструктора
    /// и из подписи не выводится. У декоративного чипа подписи нет отдельно —
    /// это и есть его текст.
    pub fn label(mut self, label: impl Into<SharedString>) -> Kbd {
        self.label = label.into();
        self
    }

    /// Идентификатор узла, если чип именованный.
    #[allow(dead_code)] // читают тесты и витрина; рендер идёт через Identity напрямую
    fn element_id(&self) -> Option<ElementId> {
        match &self.identity {
            Identity::Named { id, .. } => Some(id.clone()),
            Identity::Decorative => None,
        }
    }

    /// Имя для диктора, если чип именованный; у декоративного — `None`.
    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        match &self.identity {
            Identity::Named { name, .. } => Some(name.clone()),
            Identity::Decorative => None,
        }
    }
}

/// Сочетание клавиш рядом: несколько чипов с промежутком 3 px и одним именем
/// на всё сочетание (как группы в `key_hints`), а не узел на каждую клавишу —
/// диктор читает сочетание целиком, а не по буквам.
#[derive(IntoElement)]
pub struct KbdCombo {
    identity: Identity,
    keys: Vec<SharedString>,
    palette: Palette,
}

impl KbdCombo {
    /// Сочетание: палитра, `id` узла и имя для диктора (собранное вызывающим,
    /// например через [`spoken_combo`]) — обязательны; `keys` — подписи клавиш
    /// на экране. Пустое имя, пустой список и пустая клавиша паникуют сразу,
    /// в том числе в release.
    pub fn new(palette: Palette, id: &'static str, name: &'static str, keys: &[&str]) -> KbdCombo {
        KbdCombo::at(palette, ElementId::from(id), name, keys.iter().map(|key| SharedString::from(*key)))
    }

    /// Сочетание в списке: стабильный составной `id` и владеющее имя.
    pub fn at<K>(
        palette: Palette,
        id: ElementId,
        name: impl Into<SharedString>,
        keys: impl IntoIterator<Item = K>,
    ) -> KbdCombo
    where
        K: Into<SharedString>,
    {
        let name: SharedString = name.into();
        assert!(!name.is_empty(), "сочетание без имени для диктора");
        let keys: Vec<SharedString> = keys.into_iter().map(|key| key.into()).collect();
        assert!(!keys.is_empty(), "сочетание без клавиш");
        assert!(keys.iter().all(|key| !key.is_empty()), "сочетание с пустой клавишей");
        KbdCombo { identity: Identity::Named { id, name }, keys, palette }
    }

    /// Сочетание с готовым произносимым именем на языке `lang`:
    /// `&["Ctrl", "K"]` — подписи те же, имя — «Control + K» (EN) / «Control + K» (RU).
    pub fn spoken(lang: Lang, palette: Palette, id: &'static str, keys: &[&str]) -> KbdCombo {
        let name = spoken_combo(lang, keys);
        assert!(!keys.is_empty(), "сочетание без клавиш");
        assert!(keys.iter().all(|key| !key.trim().is_empty()), "сочетание с пустой клавишей");
        assert!(!name.is_empty(), "сочетание без имени для диктора");
        KbdCombo {
            identity: Identity::Named { id: ElementId::from(id), name: SharedString::from(name) },
            keys: keys.iter().map(|key| SharedString::from(*key)).collect(),
            palette,
        }
    }

    /// Декоративное сочетание без узла доступности (внутри уже названного
    /// элемента): чипы те же, роли и имени нет.
    pub fn decorative<K>(palette: Palette, keys: impl IntoIterator<Item = K>) -> KbdCombo
    where
        K: Into<SharedString>,
    {
        let keys: Vec<SharedString> = keys.into_iter().map(|key| key.into()).collect();
        assert!(!keys.is_empty(), "сочетание без клавиш");
        assert!(keys.iter().all(|key| !key.is_empty()), "сочетание с пустой клавишей");
        KbdCombo { identity: Identity::Decorative, keys, palette }
    }

    /// Идентификатор узла, если сочетание именованное.
    #[allow(dead_code)]
    fn element_id(&self) -> Option<ElementId> {
        match &self.identity {
            Identity::Named { id, .. } => Some(id.clone()),
            Identity::Decorative => None,
        }
    }

    /// Имя для диктора, если сочетание именованное; у декоративного — `None`.
    #[allow(dead_code)]
    fn accessible_name(&self) -> Option<SharedString> {
        match &self.identity {
            Identity::Named { name, .. } => Some(name.clone()),
            Identity::Decorative => None,
        }
    }

    /// Подписи клавиш в порядке следования.
    #[allow(dead_code)]
    fn key_labels(&self) -> &[SharedString] {
        &self.keys
    }
}

/// Произносимое имя одной клавиши на языке `lang` по её подписи: известные
/// клавиши — словами («Пробел», «Стрелка вверх»), одиночные буквы и цифры —
/// заглавной («К», «K», «5»), F-клавиши — как есть («f5» → «F5»), всё остальное
/// (включая кириллические подписи) — без изменений.
pub fn spoken_key(lang: Lang, key: &str) -> String {
    let shown = key.trim();
    // Кириллические подписи («Пробел», «Стрелка вверх») тоже без регистра:
    // `to_ascii_lowercase` их не трогает, и «Пробел» с заглавной не совпал бы со строчным ключом.
    let norm = shown.to_lowercase();
    match norm.as_str() {
        "ctrl" | "control" => return word(lang, "Control", "Control"),
        "shift" => return word(lang, "Shift", "Shift"),
        "alt" => return word(lang, "Alt", "Alt"),
        "enter" | "return" => return word(lang, "Enter", "Enter"),
        "esc" | "escape" => return word(lang, "Esc", "Escape"),
        "space" | "пробел" => return word(lang, "Пробел", "Space"),
        "tab" => return word(lang, "Tab", "Tab"),
        "backspace" => return word(lang, "Backspace", "Backspace"),
        "delete" | "del" => return word(lang, "Delete", "Delete"),
        "insert" | "ins" => return word(lang, "Insert", "Insert"),
        "home" => return word(lang, "Home", "Home"),
        "end" => return word(lang, "End", "End"),
        "pageup" | "page up" => return word(lang, "Page Up", "Page Up"),
        "pagedown" | "page down" => return word(lang, "Page Down", "Page Down"),
        "arrowup" | "up" | "↑" => return word(lang, "Стрелка вверх", "Up arrow"),
        "arrowdown" | "down" | "↓" => return word(lang, "Стрелка вниз", "Down arrow"),
        "arrowleft" | "left" | "←" => return word(lang, "Стрелка влево", "Left arrow"),
        "arrowright" | "right" | "→" => return word(lang, "Стрелка вправо", "Right arrow"),
        "plus" | "+" => return word(lang, "Плюс", "Plus"),
        "minus" | "-" => return word(lang, "Минус", "Minus"),
        "," => return word(lang, "Запятая", "Comma"),
        "." => return word(lang, "Точка", "Period"),
        _ => {}
    };
    if is_f_key(&norm) {
        return shown.to_ascii_uppercase();
    }
    if shown.chars().count() == 1 {
        return shown.to_uppercase();
    }
    shown.to_owned()
}

/// Имя клавиши на языке `lang`: русское слово и английский вариант.
fn word(lang: Lang, ru: &str, en: &str) -> String {
    match lang {
        Lang::Ru => ru.to_owned(),
        Lang::En => en.to_owned(),
    }
}

/// F-клавиша по нормализованной (строчной) подписи: `f` и цифры, как `f5`, `f12`.
fn is_f_key(norm: &str) -> bool {
    let mut chars = norm.chars();
    matches!(chars.next(), Some('f')) && {
        let rest = chars.as_str();
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
    }
}

/// Произносимое имя сочетания: клавиши словами через « + » —
/// `&["Ctrl", "K"]` → «Control + K». Пустой список — пустая строка.
pub fn spoken_combo(lang: Lang, keys: &[&str]) -> String {
    keys.iter().map(|key| spoken_key(lang, key)).collect::<Vec<_>>().join(" + ")
}

/// Цвет GPUI из канала палитры (как `col` в примере окна).
fn col(color: gpui::Rgba) -> gpui::Hsla {
    color.into()
}

/// Оформление чипа на готовом элементе: высота, поля, радиус, рамка, фон и
/// моноширинный текст — числа из `docs/STYLE.md` §4 и `kbd` в `anvil-ui`.
fn chip<E>(element: E, label: SharedString, palette: &Palette) -> E
where
    E: Styled + ParentElement,
{
    element
        .h(sizes::px(sizes::KBD_H))
        .px(sizes::px(PAD_X))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
        .rounded(sizes::px(sizes::RADIUS_SMALL))
        .border_1()
        .border_color(col(palette.border))
        .bg(col(palette.raised))
        .font(TEXT.font())
        .text_size(TEXT.size_px())
        .text_color(col(palette.weak))
        .child(label)
}

impl RenderOnce for Kbd {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        // Проверки — assert!, не debug_assert!: пустое имя или подпись не
        // должны молча уходить в release. Палитра пришла конструктором —
        // запасной темы здесь нет и быть не может.
        assert!(!self.label.is_empty(), "клавиша без подписи");
        let palette = self.palette;
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "клавиша без имени для диктора");
                chip(div().id(id.clone()).role(Role::Label).aria_label(name.clone()), self.label.clone(), &palette)
                    .into_any_element()
            }
            Identity::Decorative => chip(div(), self.label.clone(), &palette).into_any_element(),
        }
    }
}

impl RenderOnce for KbdCombo {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        assert!(!self.keys.is_empty(), "сочетание без клавиш");
        assert!(self.keys.iter().all(|key| !key.is_empty()), "сочетание с пустой клавишей");
        let palette = self.palette;
        let mut row = div().flex().flex_row().items_center().gap(sizes::px(GAP));
        for key in &self.keys {
            row = row.child(chip(div(), key.clone(), &palette));
        }
        match &self.identity {
            Identity::Named { id, name } => {
                assert!(!name.is_empty(), "сочетание без имени для диктора");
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

    fn contrast(a: gpui::Rgba, b: gpui::Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: gpui::Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Числа чипа — из таблиц набора, текст — моноширинный 11.5 без полужирного.
    #[test]
    #[allow(clippy::assertions_on_constants)] // TEXT — константа набора, утверждение именно о её значении
    fn chip_numbers_match_the_kit() {
        assert_eq!(sizes::KBD_H, 19.0);
        assert_eq!(sizes::RADIUS_SMALL, 4.0);
        assert_eq!(PAD_X, 5.0);
        assert_eq!(GAP, 3.0);
        assert_eq!(TEXT.size, 11.5);
        assert_eq!(TEXT.family, crate::typography::FONT_MONO);
        assert!(!TEXT.semibold);
    }

    /// Цвета чипа обеих тем: `weak` на `raised` держит контраст 4.5:1 текста.
    #[test]
    fn chip_text_reads_on_its_fill() {
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                let ratio = contrast(p.weak, p.raised);
                assert!(ratio >= 4.5, "weak/raised / {} / dark {dark}: {ratio:.2}:1", accent.name);
                assert_eq!(p.raised.a, 1.0, "заливка непрозрачна, контраст не зависит от фона под чипом");
            }
        }
    }

    #[test]
    fn constructor_defaults_label_to_name() {
        let key = Kbd::new(palette(), "save-key", "Ctrl+S");
        assert_eq!(key.element_id(), Some(ElementId::from("save-key")));
        assert_eq!(key.accessible_name().as_deref(), Some("Ctrl+S"));
        assert_eq!(&*key.label, "Ctrl+S");
        assert!(!key.palette.dark, "палитра конструктора — переданная светлая, не запасная тёмная");
        let relabeled = Kbd::new(palette(), "page-key", "страница").label("PgUp");
        assert_eq!(relabeled.accessible_name().as_deref(), Some("страница"), "имя не выводится из подписи");
        assert_eq!(&*relabeled.label, "PgUp");
    }

    #[test]
    #[should_panic(expected = "клавиша без имени для диктора")]
    fn empty_name_panics_in_release_too() {
        let _ = Kbd::new(palette(), "empty-key", "");
    }

    #[test]
    #[should_panic(expected = "сочетание без клавиш")]
    fn empty_combo_panics_in_release_too() {
        let _ = KbdCombo::new(palette(), "empty-combo", "пусто", &[]);
    }

    #[test]
    #[should_panic(expected = "сочетание с пустой клавишей")]
    fn empty_key_in_combo_panics_in_release_too() {
        let _ = KbdCombo::new(palette(), "blank-key", "пустая клавиша", &["Ctrl", ""]);
    }

    #[test]
    fn list_keys_get_stable_distinct_ids() {
        let first = Kbd::at(palette(), ElementId::named_usize("key-hint", 0), "Первая клавиша");
        let second = Kbd::at(palette(), ElementId::named_usize("key-hint", 1), "Вторая клавиша");
        let rebuilt = Kbd::at(palette(), ElementId::named_usize("key-hint", 0), "Первая клавиша");
        assert_ne!(first.element_id(), second.element_id());
        assert_eq!(first.element_id(), rebuilt.element_id());
        assert_eq!(first.element_id(), Some(ElementId::from(("key-hint", 0usize))));
    }

    #[test]
    fn owned_name_needs_no_leak() {
        // Имя собрано в format! и исходная строка уронена до проверок:
        // чип держит владеющую копию, утечка не нужна и недоступна из API.
        let key = {
            let dynamic = format!("Сохранить {}", "проект-7");
            Kbd::at(palette(), ElementId::named_usize("open-key", 7), dynamic)
        };
        assert_eq!(key.accessible_name().as_deref(), Some("Сохранить проект-7"));
        assert_eq!(&*key.label, "Сохранить проект-7", "подпись по умолчанию — то же имя");
    }

    #[test]
    fn decorative_has_no_node() {
        let key = Kbd::decorative(palette(), "Ctrl");
        assert_eq!(key.element_id(), None);
        assert_eq!(key.accessible_name(), None);
        assert_eq!(&*key.label, "Ctrl");
        assert!(!key.palette.dark, "у декоративного чипа палитра тоже переданная");
        let combo = KbdCombo::decorative(palette(), ["Ctrl", "K"]);
        assert_eq!(combo.element_id(), None);
        assert_eq!(combo.accessible_name(), None);
        let labels: Vec<&str> = combo.key_labels().iter().map(|k| &**k).collect();
        assert_eq!(labels, ["Ctrl", "K"]);
    }

    #[test]
    fn combo_keeps_keys_and_name() {
        let combo = KbdCombo::new(palette(), "palette-keys", "палитра", &["Ctrl", "K"]);
        assert_eq!(combo.element_id(), Some(ElementId::from("palette-keys")));
        assert_eq!(combo.accessible_name().as_deref(), Some("палитра"));
        assert!(!combo.palette.dark, "палитра конструктора не подменяется запасной");
        let labels: Vec<&str> = combo.key_labels().iter().map(|k| &**k).collect();
        assert_eq!(labels, ["Ctrl", "K"]);
        let spoken = KbdCombo::spoken(Lang::En, palette(), "palette-keys-en", &["Ctrl", "K"]);
        assert_eq!(spoken.accessible_name().as_deref(), Some("Control + K"));
    }

    #[test]
    fn spoken_key_names_known_keys_in_both_languages() {
        for (key, ru, en) in [
            ("Ctrl", "Control", "Control"),
            ("control", "Control", "Control"),
            ("Shift", "Shift", "Shift"),
            ("Alt", "Alt", "Alt"),
            ("Enter", "Enter", "Enter"),
            ("Esc", "Esc", "Escape"),
            ("Space", "Пробел", "Space"),
            ("Tab", "Tab", "Tab"),
            ("Backspace", "Backspace", "Backspace"),
            ("Delete", "Delete", "Delete"),
            ("PageUp", "Page Up", "Page Up"),
            ("ArrowUp", "Стрелка вверх", "Up arrow"),
            ("↑", "Стрелка вверх", "Up arrow"),
            ("ArrowDown", "Стрелка вниз", "Down arrow"),
            ("ArrowLeft", "Стрелка влево", "Left arrow"),
            ("ArrowRight", "Стрелка вправо", "Right arrow"),
            ("+", "Плюс", "Plus"),
            (",", "Запятая", "Comma"),
        ] {
            assert_eq!(spoken_key(Lang::Ru, key), ru, "RU {key}");
            assert_eq!(spoken_key(Lang::En, key), en, "EN {key}");
        }
    }

    #[test]
    fn spoken_key_reads_letters_digits_and_f_keys() {
        assert_eq!(spoken_key(Lang::Ru, "k"), "K");
        assert_eq!(spoken_key(Lang::En, "k"), "K");
        assert_eq!(spoken_key(Lang::Ru, "5"), "5");
        assert_eq!(spoken_key(Lang::En, "f5"), "F5");
        assert_eq!(spoken_key(Lang::Ru, "F12"), "F12");
        assert_eq!(spoken_key(Lang::En, " F5 "), "F5");
    }

    /// Кириллица: подпись как есть (заглавной одиночная буква), русское имя
    /// клавиши в EN переводится, неизвестные кириллические подписи не теряются.
    #[test]
    fn spoken_key_passes_cyrillic_through() {
        assert_eq!(spoken_key(Lang::Ru, "к"), "К");
        assert_eq!(spoken_key(Lang::En, "к"), "К");
        assert_eq!(spoken_key(Lang::Ru, "К"), "К");
        assert_eq!(spoken_key(Lang::Ru, "Пробел"), "Пробел");
        assert_eq!(spoken_key(Lang::En, "Пробел"), "Space");
        assert_eq!(spoken_key(Lang::Ru, "Ввод"), "Ввод");
        assert_eq!(spoken_key(Lang::En, "Ввод"), "Ввод");
    }

    #[test]
    fn spoken_combo_joins_keys_with_plus() {
        assert_eq!(spoken_combo(Lang::En, &["Ctrl", "K"]), "Control + K");
        assert_eq!(spoken_combo(Lang::Ru, &["Ctrl", "K"]), "Control + K");
        assert_eq!(spoken_combo(Lang::Ru, &["Alt", "Enter"]), "Alt + Enter");
        assert_eq!(spoken_combo(Lang::En, &["Space"]), "Space");
        assert_eq!(spoken_combo(Lang::En, &[] as &[&str]), "");
    }
}
