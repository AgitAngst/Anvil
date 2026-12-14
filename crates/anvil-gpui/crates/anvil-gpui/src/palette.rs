//! Цвета набора: палитра обеих тем и шесть акцентов.
//!
//! Те же 19 токенов и те же значения, что в `anvil-ui` (`theme.rs`) и в
//! таблицах `docs/STYLE.md` §2.1–2.2; расхождение с любым из двух — дефект,
//! его ловит тест сверки внизу файла. Цвета в коде вида не пишутся: только
//! поля [`Palette`].
//!
//! Любой текст держит не меньше 4.5:1 к своему фону (WCAG 2.2 AA) в обеих
//! темах и со всеми акцентами — следит тест контраста внизу файла.

use gpui::Rgba;

/// Акцент одной темы.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Swatch {
    /// Заливка главной кнопки, полоса прогресса, выбранное.
    pub fill: Rgba,
    /// Текст и значки поверх `fill`.
    pub on_fill: Rgba,
    /// Акцентный текст на обычном фоне: ссылки, выбранная вкладка.
    pub text: Rgba,
}

/// Фирменный цвет программы — в тёмной и светлой теме.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Accent {
    pub name: &'static str,
    pub dark: Swatch,
    pub light: Swatch,
}

impl Accent {
    /// Anvil: центр, на котором держится всё остальное. Свободный участок круга оттенков (около 262°):
    /// не янтарь, не розовый и не цвета статусов (ошибка — красный, успех — зелёный).
    pub const VIOLET: Accent = Accent {
        name: "Violet",
        dark: Swatch { fill: rgb(0xAB7CF6), on_fill: rgb(0x150A31), text: rgb(0xBF9FFB) },
        light: Swatch { fill: rgb(0x7439D9), on_fill: rgb(0xFFFFFF), text: rgb(0x6229C4) },
    };
    /// Янтарный.
    pub const AMBER: Accent = Accent {
        name: "Amber",
        dark: Swatch { fill: rgb(0xF2B54A), on_fill: rgb(0x1C1403), text: rgb(0xF2B54A) },
        light: Swatch { fill: rgb(0xF2B54A), on_fill: rgb(0x1C1403), text: rgb(0x8A5A00) },
    };
    /// Tetrachrome: бирюза.
    pub const TEAL: Accent = Accent {
        name: "Teal",
        dark: Swatch { fill: rgb(0x3CC8B4), on_fill: rgb(0x04201C), text: rgb(0x4FD6C3) },
        light: Swatch { fill: rgb(0x0E7C70), on_fill: rgb(0xFFFFFF), text: rgb(0x0B6E63) },
    };
    /// FFMincer: фарш.
    pub const ROSE: Accent = Accent {
        name: "Rose",
        dark: Swatch { fill: rgb(0xF0647A), on_fill: rgb(0x22060B), text: rgb(0xF4808F) },
        light: Swatch { fill: rgb(0xC22D48), on_fill: rgb(0xFFFFFF), text: rgb(0xB3263F) },
    };
    /// Нейтральный синий — для программ без своего цвета.
    pub const BLUE: Accent = Accent {
        name: "Blue",
        dark: Swatch { fill: rgb(0x6C9EF8), on_fill: rgb(0x06142E), text: rgb(0x86B0FA) },
        light: Swatch { fill: rgb(0x2A5FD0), on_fill: rgb(0xFFFFFF), text: rgb(0x2556C0) },
    };
    /// Klavesin: сливовый, 290°.
    pub const PLUM: Accent = Accent {
        name: "Plum",
        dark: Swatch { fill: rgb(0xCB81D9), on_fill: rgb(0x170A1A), text: rgb(0xE1A0EE) },
        light: Swatch { fill: rgb(0xAA39C0), on_fill: rgb(0xFFFFFF), text: rgb(0x792989) },
    };

    pub const ALL: [Accent; 6] = [Self::VIOLET, Self::AMBER, Self::TEAL, Self::ROSE, Self::BLUE, Self::PLUM];

    pub fn swatch(&self, dark: bool) -> Swatch {
        if dark { self.dark } else { self.light }
    }
}

/// Акцент по умолчанию — `BLUE`: новый набор или программа без своего цвета
/// сначала берёт нейтральный синий (как `accent(ctx)` в `anvil-ui`).
impl Default for Accent {
    fn default() -> Accent {
        Accent::BLUE
    }
}

/// Выбор акцента одним именем — то, что хранится в настройках программы и
/// сериализуется ([`AccentChoice`]). Сам [`Accent`] — пара свотчей GPUI,
/// в файл настроек ему делать нечего; имя ↔ константа держат две функции ниже.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum AccentChoice {
    Violet,
    Amber,
    Teal,
    Rose,
    /// Нейтральный синий — акцент по умолчанию (как [`Accent::default`]).
    #[default]
    Blue,
    Plum,
}

impl AccentChoice {
    /// Все выборы, в порядке [`Accent::ALL`].
    pub const ALL: [AccentChoice; 6] = [
        AccentChoice::Violet,
        AccentChoice::Amber,
        AccentChoice::Teal,
        AccentChoice::Rose,
        AccentChoice::Blue,
        AccentChoice::Plum,
    ];

    /// Константа набора по выбору.
    pub fn accent(self) -> Accent {
        match self {
            AccentChoice::Violet => Accent::VIOLET,
            AccentChoice::Amber => Accent::AMBER,
            AccentChoice::Teal => Accent::TEAL,
            AccentChoice::Rose => Accent::ROSE,
            AccentChoice::Blue => Accent::BLUE,
            AccentChoice::Plum => Accent::PLUM,
        }
    }

    /// Выбор по константе набора (сравнение по имени — константы не `Copy`-сравнимы иначе как по значению).
    pub fn of(accent: Accent) -> Option<AccentChoice> {
        AccentChoice::ALL.iter().copied().find(|choice| choice.accent().name == accent.name)
    }
}

impl Accent {
    /// Выбор этого акцента — для настроек программы (`KitSettings::accent`).
    pub fn choice(self) -> Option<AccentChoice> {
        AccentChoice::of(self)
    }
}

/// То же, что `gpui::rgb`, но `const` (у GPUI функция не константная).
const fn rgb(hex: u32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.0,
        g: ((hex >> 8) & 0xff) as f32 / 255.0,
        b: (hex & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

/// Все цвета одной темы с текущим акцентом: флаг темы и 19 токенов.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Самый нижний фон окна: центральная область.
    pub bg: Rgba,
    /// Боковые панели, шапка, полоса задач.
    pub surface: Rgba,
    /// Карточки поверх фона.
    pub card: Rgba,
    /// Кнопки, поля, дорожки переключателей.
    pub raised: Rgba,
    /// Подсветка под курсором.
    pub hover: Rgba,
    /// Разделители и рамки карточек.
    pub border: Rgba,
    /// Рамка под курсором, рамка полей.
    pub border_strong: Rgba,
    /// Фон поля ввода.
    pub field: Rgba,
    /// Фон всплывающего слоя: меню, выпадающий список. На ступень выше `card`, чтобы меню не сливалось
    /// с карточкой или диалогом под ним.
    pub popup: Rgba,
    /// Пункт меню под курсором: заметнее, чем `hover` на `popup`.
    pub popup_hover: Rgba,
    pub text: Rgba,
    /// Второстепенный текст: подписи, пояснения.
    pub weak: Rgba,
    /// Самое тихое: плейсхолдеры, неактивные значки. Не для важного текста.
    pub faint: Rgba,
    /// Заливка акцентом: главная кнопка, полоса прогресса, включённый переключатель.
    pub accent: Rgba,
    /// Текст и значки поверх заливки.
    pub on_accent: Rgba,
    /// Акцентный текст на обычном фоне: ссылки, выбранная вкладка, рамка фокуса.
    pub accent_text: Rgba,
    pub success: Rgba,
    pub warning: Rgba,
    pub danger: Rgba,
}

impl Palette {
    pub fn new(dark: bool, accent: Accent) -> Palette {
        let a = accent.swatch(dark);
        if dark {
            Palette {
                dark,
                bg: rgb(0x0F0F11),
                surface: rgb(0x161618),
                card: rgb(0x1C1C1F),
                raised: rgb(0x252529),
                hover: rgb(0x2B2B30),
                border: rgb(0x2C2C31),
                border_strong: rgb(0x3D3D44),
                field: rgb(0x121214),
                popup: rgb(0x252529),
                popup_hover: rgb(0x323238),
                text: rgb(0xECECEE),
                weak: rgb(0xA0A0A8),
                faint: rgb(0x6E6E76),
                accent: a.fill,
                on_accent: a.on_fill,
                accent_text: a.text,
                success: rgb(0x4CC38A),
                warning: rgb(0xE5B54A),
                danger: rgb(0xF2676B),
            }
        } else {
            Palette {
                dark,
                bg: rgb(0xF3F3F4),
                surface: rgb(0xFAFAFA),
                card: rgb(0xFFFFFF),
                raised: rgb(0xF0F0F2),
                hover: rgb(0xE8E8EB),
                border: rgb(0xE2E2E5),
                border_strong: rgb(0xCBCBD0),
                field: rgb(0xFFFFFF),
                popup: rgb(0xF0F0F2),
                popup_hover: rgb(0xDCDCDF),
                text: rgb(0x17171A),
                weak: rgb(0x55555D),
                faint: rgb(0x8A8A92),
                accent: a.fill,
                on_accent: a.on_fill,
                accent_text: a.text,
                success: rgb(0x16703F),
                warning: rgb(0x8F5F00),
                danger: rgb(0xC4303A),
            }
        }
    }

    /// Мягкая подложка цвета: бейджи, выбранная строка, баннер. Цвет с
    /// прозрачностью 16 % в тёмной теме и 12 % в светлой; поверх непрозрачного
    /// фона даёт тот же оттенок, что `soft` в `anvil-ui`.
    pub fn soft(&self, color: Rgba) -> Rgba {
        color.opacity(if self.dark { 0.16 } else { 0.12 })
    }

    /// Непрозрачная мягкая подложка — мягкая поверх `card`. Из неё бейджи и Danger-кнопка:
    /// так контраст не зависит от того, на чём они лежат (выбранная строка, панель, карточка).
    ///
    /// Считается с шагом 1/255, как `Color32` в `anvil-ui`: без округления
    /// тёмная подложка `danger` даёт 4.48:1 вместо наборных 4.53:1 и пара
    /// «Danger на подложке» не держит порог 4.5:1.
    pub fn badge_fill(&self, color: Rgba) -> Rgba {
        let factor = if self.dark { 0.16 } else { 0.12 };
        let chan = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u32;
        let soft = |c: f32| ((chan(c) as f32 * factor) + 0.5) as u32;
        let alpha = ((chan(color.a) as f32 * factor) + 0.5) as u32;
        let rest = 1.0 - alpha as f32 / 255.0;
        let mix = |top: u32, under: f32| ((top as f32 + under * rest).round().min(255.0)) as u32;
        rgb((mix(soft(color.r), chan(self.card.r) as f32) << 16)
            | (mix(soft(color.g), chan(self.card.g) as f32) << 8)
            | mix(soft(color.b), chan(self.card.b) as f32))
    }

    /// Тень всплывающего слоя — та же, что `popup_shadow()` в `anvil-ui` и в
    /// `docs/STYLE.md`: сдвиг вниз 8, размытие 24, распространения нет, чёрный
    /// с прозрачностью 200/255 в тёмной теме и 70/255 в светлой. Производная
    /// от флага темы, нового токена не вводит.
    pub fn popup_shadow(&self) -> gpui::BoxShadow {
        let alpha = if self.dark { 200.0 } else { 70.0 } / 255.0;
        gpui::BoxShadow {
            color: Rgba { r: 0.0, g: 0.0, b: 0.0, a: alpha }.into(),
            offset: gpui::point(gpui::px(0.0), gpui::px(8.0)),
            blur_radius: gpui::px(24.0),
            spread_radius: gpui::px(0.0),
            inset: false,
        }
    }
}

/// Полупрозрачное `top` поверх непрозрачного `under` — каким его видит глаз.
pub fn over(top: Rgba, under: Rgba) -> Rgba {
    let rest = 1.0 - top.a;
    Rgba {
        r: top.r * top.a + under.r * rest,
        g: top.g * top.a + under.g * rest,
        b: top.b * top.a + under.b * rest,
        a: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Отношение контраста по WCAG 2.2: от 1 (одинаковые) до 21 (чёрное к белому).
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn channel(c: f32) -> f32 {
            if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let luminance = |c: Rgba| 0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b);
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Hex цвета палитры (каналы лежат на шаге 1/255).
    fn hex_of(c: Rgba) -> u32 {
        let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
        (ch(c.r) << 16) | (ch(c.g) << 8) | ch(c.b)
    }

    #[test]
    fn every_text_reads_on_its_background() {
        let mut failures = Vec::new();
        for accent in Accent::ALL {
            for dark in [true, false] {
                let p = Palette::new(dark, accent);
                let theme = if dark { "тёмная" } else { "светлая" };
                let mut pairs = vec![
                    ("текст на фоне", p.text, p.bg),
                    ("текст на карточке", p.text, p.card),
                    ("текст на кнопке", p.text, p.raised),
                    ("подпись на панели", p.weak, p.surface),
                    ("подпись на карточке", p.weak, p.card),
                    ("подпись на кнопке", p.weak, p.raised),
                    ("акцентный текст на панели", p.accent_text, p.surface),
                    ("акцентный текст на карточке", p.accent_text, p.card),
                    ("надпись главной кнопки", p.on_accent, p.accent),
                    ("акцент на выбранной строке", p.accent_text, over(p.soft(p.accent), p.surface)),
                    ("текст на выбранной строке", p.text, over(p.soft(p.accent), p.surface)),
                    ("текст на выбранной строке Пульта", p.text, p.raised),
                    ("текст под курсором", p.text, p.hover),
                    ("подпись под курсором", p.weak, p.hover),
                    ("акцентный текст на выбранной строке Пульта", p.accent_text, p.raised),
                    ("нейтральный знак", p.text, p.raised),
                    ("Danger-кнопка", p.danger, p.badge_fill(p.danger)),
                    ("значение ползунка на фоне", p.weak, p.bg),
                    ("пункт меню", p.text, p.popup),
                    ("значок пункта меню", p.weak, p.popup),
                    ("пункт меню под курсором", p.text, p.popup_hover),
                    ("значок пункта меню под курсором", p.weak, p.popup_hover),
                    ("опасный пункт меню", p.danger, p.popup),
                ];
                for (name, tone) in [
                    ("подпись", p.weak),
                    ("акцент", p.accent_text),
                    ("успех", p.success),
                    ("внимание", p.warning),
                    ("ошибка", p.danger),
                ] {
                    pairs.push((name, tone, p.card));
                    pairs.push((name, tone, p.badge_fill(tone)));
                }
                for (what, text, background) in pairs {
                    let ratio = contrast(text, background);
                    if ratio < 4.5 {
                        failures.push(format!("{} / {theme}: {what} — {ratio:.2}:1", accent.name));
                    }
                }
            }
        }
        failures.dedup();
        // Кромка янтарного знака в светлой теме — графика: не меньше 3:1 ко всем светлым фонам.
        let p = Palette::new(false, Accent::VIOLET);
        let edge = over(Rgba { r: 0.0, g: 0.0, b: 0.0, a: 89.0 / 255.0 }, Accent::AMBER.light.fill);
        for (what, under) in
            [("bg", p.bg), ("surface", p.surface), ("card", p.card), ("raised", p.raised), ("hover", p.hover)]
        {
            let ratio = contrast(edge, under);
            if ratio < 3.0 {
                failures.push(format!("кромка янтарного знака на {what} — {ratio:.2}:1"));
            }
        }
        assert!(failures.is_empty(), "контраст ниже 4.5:1 (у графики — 3:1):\n{}", failures.join("\n"));
    }

    /// Меню — поднятый слой: непрозрачное, не цвета карточки и фона под ним;
    /// пункт под курсором и разделитель на нём заметнее, чем `hover` и `border`.
    #[test]
    fn the_popup_layer_stands_out() {
        let gap = |a: Rgba, b: Rgba| -> i32 {
            (0..3)
                .map(|i| {
                    let (x, y) = match i {
                        0 => (a.r, b.r),
                        1 => (a.g, b.g),
                        _ => (a.b, b.b),
                    };
                    ((x - y).abs() * 255.0).round() as i32
                })
                .sum()
        };
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::BLUE);
            assert!((p.popup.a - 1.0).abs() < f32::EPSILON, "dark {dark}: меню непрозрачное");
            assert_ne!(hex_of(p.popup), hex_of(p.card), "dark {dark}: меню сливалось бы с карточкой");
            assert_ne!(hex_of(p.popup), hex_of(p.bg), "dark {dark}");
            assert!(gap(p.border_strong, p.popup) > gap(p.border, p.popup), "dark {dark}: разделитель");
            assert!(gap(p.popup_hover, p.popup) > gap(p.hover, p.popup), "dark {dark}: подсветка");
            assert!(gap(p.popup_hover, p.popup) >= 24, "dark {dark}: подсветка слабее 24 из 765");
        }
    }

    /// Тень всплывающего — числа `docs/STYLE.md` и `anvil-ui::popup_shadow()`:
    /// сдвиг (0, 8), размытие 24, без распространения, чёрный 200/70.
    #[test]
    fn popup_shadow_matches_style() {
        for (dark, alpha) in [(true, 200.0 / 255.0), (false, 70.0 / 255.0)] {
            let shadow = Palette::new(dark, Accent::BLUE).popup_shadow();
            assert_eq!(shadow.offset.x, gpui::px(0.0), "dark {dark}");
            assert_eq!(shadow.offset.y, gpui::px(8.0), "dark {dark}");
            assert_eq!(shadow.blur_radius, gpui::px(24.0), "dark {dark}");
            assert_eq!(shadow.spread_radius, gpui::px(0.0), "dark {dark}");
            assert!(!shadow.inset, "dark {dark}");
            assert!((shadow.color.a - alpha).abs() < 1e-6, "dark {dark}: альфа тени");
            assert_eq!(shadow.color.h, 0.0, "dark {dark}: чёрный");
            assert_eq!(shadow.color.s, 0.0, "dark {dark}");
            assert_eq!(shadow.color.l, 0.0, "dark {dark}");
        }
    }

    #[test]
    fn default_accent_is_blue() {
        assert_eq!(Accent::default(), Accent::BLUE);
        assert_eq!(hex_of(Palette::new(true, Accent::default()).accent), 0x6C9EF8);
        assert_eq!(hex_of(Palette::new(false, Accent::default()).accent), 0x2A5FD0);
    }

    #[test]
    fn accent_choice_round_trips_every_accent() {
        assert_eq!(AccentChoice::default(), AccentChoice::Blue);
        for (choice, accent) in AccentChoice::ALL.iter().zip(Accent::ALL) {
            assert_eq!(choice.accent(), accent, "{choice:?}");
            assert_eq!(AccentChoice::of(accent), Some(*choice), "{choice:?}");
            assert_eq!(accent.choice(), Some(*choice), "{choice:?}");
        }
    }

    // --- Сверка hex с docs/STYLE.md и с anvil-ui (требование 2.1) ---

    const STYLE: &str = include_str!("../../../../../docs/STYLE.md");
    const UI_THEME: &str = include_str!("../../../../../crates/anvil-ui/src/theme.rs");

    /// Все `#RRGGBB` строки в порядке следования.
    fn hexes_in(line: &str) -> Vec<u32> {
        let bytes = line.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'#'
                && i + 6 < bytes.len()
                && let Ok(v) = u32::from_str_radix(&line[i + 1..i + 7], 16)
            {
                out.push(v);
                i += 7;
                continue;
            }
            i += 1;
        }
        out
    }

    /// Строки таблицы между заголовками `from` и `to` (до конца файла, если `to` пуст).
    fn table_rows<'a>(doc: &'a str, from: &str, to: &str) -> Vec<&'a str> {
        let start = doc.find(from).unwrap_or_else(|| panic!("в STYLE.md нет раздела {from}"));
        let rest = &doc[start + from.len()..];
        let rest = match rest.find(to) {
            Some(end) if !to.is_empty() => &rest[..end],
            _ => rest,
        };
        rest.lines().filter(|l| l.trim_start().starts_with("| `")).collect()
    }

    /// Имя первого поля строки таблицы вида `| \`name\` | …`.
    fn row_name(line: &str) -> &str {
        let cell = line.split('|').nth(1).unwrap_or("");
        cell.trim().trim_matches('`')
    }

    /// Токены §2.1: (имя, тёмная, светлая).
    fn style_tokens() -> Vec<(String, u32, u32)> {
        table_rows(STYLE, "### 2.1.", "### 2.2.")
            .into_iter()
            .map(|line| {
                let hexes = hexes_in(line);
                assert_eq!(hexes.len(), 2, "строка токена в STYLE.md: {line}");
                (row_name(line).to_owned(), hexes[0], hexes[1])
            })
            .collect()
    }

    /// Акценты §2.2: (имя, [тёмная заливка/на ней/текст, светлая заливка/на ней/текст]).
    fn style_accents() -> Vec<(String, [u32; 6])> {
        table_rows(STYLE, "### 2.2.", "### 2.3.")
            .into_iter()
            .map(|line| {
                let hexes = hexes_in(line);
                assert_eq!(hexes.len(), 6, "строка акцента в STYLE.md: {line}");
                (row_name(line).to_owned(), hexes.try_into().unwrap())
            })
            .collect()
    }

    /// Значение `field: rgb(0xRRGGBB)` полей `Palette::new` в `anvil-ui`.
    fn ui_token(segment: &str, field: &str) -> u32 {
        let needle = format!("{field}: rgb(0x");
        let at = segment.find(&needle).unwrap_or_else(|| panic!("в anvil-ui нет поля {field}"));
        u32::from_str_radix(&segment[at + needle.len()..at + needle.len() + 6], 16).unwrap()
    }

    /// Сегменты тёмной и светлой веток `Palette::new` в `anvil-ui`.
    fn ui_palette_segments() -> (&'static str, &'static str) {
        let new_at = UI_THEME.find("pub fn new(dark: bool, accent: Accent)").expect("в anvil-ui нет Palette::new");
        let dark_from = UI_THEME[new_at..].find("if dark {").expect("в anvil-ui нет ветки тёмной темы") + new_at;
        let split = UI_THEME[dark_from..].find("} else {").expect("в anvil-ui нет ветки светлой темы") + dark_from;
        (&UI_THEME[dark_from..split], &UI_THEME[split..])
    }

    /// Шесть hex константы акцента в `anvil-ui`, по порядку: тёмная тройка, светлая тройка.
    fn ui_accent_hexes(name: &str) -> [u32; 6] {
        let start =
            UI_THEME.find(&format!("pub const {name}: Accent")).unwrap_or_else(|| panic!("в anvil-ui нет {name}"));
        let rest = &UI_THEME[start..];
        let end = rest.find("\n    pub const ").map(|e| start + e).unwrap_or(UI_THEME.len());
        let mut hexes = Vec::new();
        let mut from = start;
        while let Some(at) = UI_THEME[from..end].find("rgb(0x") {
            let at = from + at + "rgb(0x".len();
            hexes.push(u32::from_str_radix(&UI_THEME[at..at + 6], 16).unwrap());
            from = at + 6;
        }
        assert_eq!(hexes.len(), 6, "константа {name} в anvil-ui: {hexes:?}");
        hexes.try_into().unwrap()
    }

    fn token_color(p: &Palette, name: &str) -> Rgba {
        match name {
            "bg" => p.bg,
            "surface" => p.surface,
            "card" => p.card,
            "raised" => p.raised,
            "hover" => p.hover,
            "border" => p.border,
            "border_strong" => p.border_strong,
            "field" => p.field,
            "popup" => p.popup,
            "popup_hover" => p.popup_hover,
            "text" => p.text,
            "weak" => p.weak,
            "faint" => p.faint,
            "success" => p.success,
            "warning" => p.warning,
            "danger" => p.danger,
            other => panic!("неизвестный токен §2.1: {other}"),
        }
    }

    /// Каждый hex таблиц §2.1/2.2 совпадает и с этим набором, и с `anvil-ui`;
    /// расхождение падает с именем токена или акцента и темой.
    #[test]
    fn palette_matches_style_and_anvil_ui() {
        let mut failures = Vec::new();
        let check = |failures: &mut Vec<String>, what: String, got: u32, want: u32| {
            if got != want {
                failures.push(format!("{what}: здесь #{got:06X}, в источнике #{want:06X}"));
            }
        };
        let tokens = style_tokens();
        assert_eq!(tokens.len(), 16, "в §2.1 должно быть 16 токенов");
        let (ui_dark, ui_light) = ui_palette_segments();
        for (name, dark_hex, light_hex) in &tokens {
            let theme = "тёмная";
            let p = Palette::new(true, Accent::BLUE);
            check(&mut failures, format!("токен {name} / {theme} (STYLE)"), hex_of(token_color(&p, name)), *dark_hex);
            check(
                &mut failures,
                format!("токен {name} / {theme} (anvil-ui)"),
                hex_of(token_color(&p, name)),
                ui_token(ui_dark, name),
            );
            let theme = "светлая";
            let p = Palette::new(false, Accent::BLUE);
            check(&mut failures, format!("токен {name} / {theme} (STYLE)"), hex_of(token_color(&p, name)), *light_hex);
            check(
                &mut failures,
                format!("токен {name} / {theme} (anvil-ui)"),
                hex_of(token_color(&p, name)),
                ui_token(ui_light, name),
            );
        }
        let accents = style_accents();
        assert_eq!(accents.len(), 6, "в §2.2 должно быть 6 акцентов");
        const NAMES: [&str; 6] = ["VIOLET", "AMBER", "TEAL", "ROSE", "BLUE", "PLUM"];
        for (i, (name, hexes)) in accents.iter().enumerate() {
            assert_eq!(name, NAMES[i], "порядок акцентов §2.2");
            let accent = Accent::ALL[i];
            let ui_hexes = ui_accent_hexes(name);
            for (dark, theme) in [(true, "тёмная"), (false, "светлая")] {
                let base = if dark { 0 } else { 3 };
                let p = Palette::new(dark, accent);
                let got = [hex_of(p.accent), hex_of(p.on_accent), hex_of(p.accent_text)];
                for (slot, (g, w)) in got.iter().zip(&hexes[base..base + 3]).enumerate() {
                    check(&mut failures, format!("акцент {name} / {theme} / слот {slot} (STYLE)"), *g, *w);
                }
                for (slot, (g, w)) in got.iter().zip(&ui_hexes[base..base + 3]).enumerate() {
                    check(&mut failures, format!("акцент {name} / {theme} / слот {slot} (anvil-ui)"), *g, *w);
                }
            }
        }
        assert!(failures.is_empty(), "hex разошёлся с источником:\n{}", failures.join("\n"));
    }
}
