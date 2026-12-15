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

    /// Пурпурный — акцент вне шести пресетов набора
    /// ([`ALL`](Accent::ALL) их не расширяет): свой акцент программы строят из
    /// [`CustomAccent::magenta`] или этой константы, а не седьмым пресетом.
    pub const MAGENTA: Accent = Accent {
        name: "Magenta",
        dark: Swatch { fill: rgb(0xFF00FF), on_fill: rgb(0x000000), text: rgb(0xFF00FF) },
        light: Swatch { fill: rgb(0xC000C0), on_fill: rgb(0xFFFFFF), text: rgb(0xA800A8) },
    };

    /// Произвольный акцент из двух заливок (тёмная/светлая тема): `on_fill` —
    /// чёрный или белый по лучшему контрасту к заливке, `text` — та же заливка,
    /// при нужности подтянутая к чёрному/белому, чтобы держал 4.5:1 к фонам темы.
    /// Имя — статическое (поле [`name`](Accent::name) не владеет строкой).
    pub fn custom(name: &'static str, dark_fill: Rgba, light_fill: Rgba) -> Accent {
        // Фоны темы плюс мягкая подложка акцента на панели — на ней accent_text тоже читается (выбранная строка).
        let dark_soft = over(dark_fill.opacity(0.16), rgb(0x161618));
        let light_soft = over(light_fill.opacity(0.12), rgb(0xFAFAFA));
        Accent {
            name,
            dark: swatch_from_fill(dark_fill, &[rgb(0x0F0F11), rgb(0x161618), rgb(0x1C1C1F), rgb(0x2B2B30), dark_soft]),
            light: swatch_from_fill(
                light_fill,
                &[rgb(0xF3F3F4), rgb(0xFAFAFA), rgb(0xFFFFFF), rgb(0xE8E8EB), light_soft],
            ),
        }
    }

    /// То же hex-тройками `0xRRGGBB` на тему — удобно из настроек и тестов.
    pub fn from_hex(name: &'static str, dark_fill: u32, light_fill: u32) -> Accent {
        Accent::custom(name, rgb(dark_fill), rgb(light_fill))
    }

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

/// Произвольный (не из шести пресетов) акцент программы: заливки тёмной и светлой
/// темы hex-тройками `0xRRGGBB`. Хранится в настройках ([`KitSettings::custom_accent`](crate::bootstrap::KitSettings))
/// рядом с пресетным [`AccentChoice`]: задан — старше пресета. Производный
/// [`accent`](CustomAccent::accent) гарантирует контраст построением (см. [`Accent::custom`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CustomAccent {
    /// Заливка главной кнопки в тёмной теме, `0xRRGGBB`.
    pub dark_fill: u32,
    /// Заливка главной кнопки в светлой теме, `0xRRGGBB`.
    pub light_fill: u32,
}

impl CustomAccent {
    /// Свои цвета из `gpui::Rgba` (альфа отбрасывается — заливки непрозрачны).
    pub fn new(dark_fill: Rgba, light_fill: Rgba) -> CustomAccent {
        CustomAccent { dark_fill: hex_of(dark_fill), light_fill: hex_of(light_fill) }
    }

    /// Свои цвета hex-тройками `0xRRGGBB` на тему.
    pub const fn from_hex(dark_fill: u32, light_fill: u32) -> CustomAccent {
        CustomAccent { dark_fill, light_fill }
    }

    /// Пурпурная заготовка — та же, что константа [`Accent::MAGENTA`], но едет
    /// в настройках числом, а не константой набора.
    pub const fn magenta() -> CustomAccent {
        CustomAccent { dark_fill: 0xFF00FF, light_fill: 0xC000C0 }
    }

    /// Акцент набора из этих заливок (имя `"Custom"` — в палитре имя не печатается).
    pub fn accent(&self) -> Accent {
        Accent::from_hex("Custom", self.dark_fill, self.light_fill)
    }
}

/// Относительная яркость WCAG 2.2 (`0` чёрный … `1` белый).
pub fn luminance(color: Rgba) -> f32 {
    fn channel(c: f32) -> f32 {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.039_28 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// Отношение контраста WCAG 2.2: `1` (одинаковые) … `21` (чёрное к белому).
pub fn contrast_ratio(a: Rgba, b: Rgba) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// Hex-тройка цвета (`0xRRGGBB`, каналы на шаге 1/255).
pub fn hex_of(color: Rgba) -> u32 {
    let ch = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (ch(color.r) << 16) | (ch(color.g) << 8) | ch(color.b)
}

fn mix_toward(color: Rgba, target: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    Rgba {
        r: color.r + (target.r - color.r) * t,
        g: color.g + (target.g - color.g) * t,
        b: color.b + (target.b - color.b) * t,
        a: 1.0,
    }
}

/// Подтянуть `fg` к чёрному или белому (что даёт лучший худший контраст ко всем
/// фонам), пока не будет не меньше `minimum` ко всем; уже проходящий — без изменений.
/// Недостижимо (фоны по разные стороны) — крайняя точка: дальше держать нечем.
pub fn ensure_contrast(fg: Rgba, backgrounds: &[Rgba], minimum: f32) -> Rgba {
    if backgrounds.iter().all(|&bg| contrast_ratio(fg, bg) >= minimum) {
        return fg;
    }
    let black = rgb(0x000000);
    let white = rgb(0xFFFFFF);
    let worst =
        |endpoint: Rgba| backgrounds.iter().map(|&bg| contrast_ratio(endpoint, bg)).fold(f32::INFINITY, f32::min);
    let target = if worst(black) >= worst(white) { black } else { white };
    for step in 1..=20 {
        let candidate = mix_toward(fg, target, step as f32 / 20.0);
        if backgrounds.iter().all(|&bg| contrast_ratio(candidate, bg) >= minimum) {
            return candidate;
        }
    }
    target
}

/// Свотч из заливки: `on_fill` — чёрный/белый по лучшему контрасту (один из них
/// всегда держит ≥ 4.58:1), `text` — заливка, подтянутая до ≥ 4.5:1 к фонам темы.
fn swatch_from_fill(fill: Rgba, theme_backgrounds: &[Rgba]) -> Swatch {
    let black = rgb(0x000000);
    let white = rgb(0xFFFFFF);
    let on_fill = if contrast_ratio(black, fill) >= contrast_ratio(white, fill) { black } else { white };
    Swatch { fill, on_fill, text: ensure_contrast(fill, theme_backgrounds, 4.5) }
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

    /// Рамка Danger-кнопки: красный наполовину (`danger.gamma_multiply(0.5)` в `anvil-ui`):
    /// цветные каналы ×0.5, прозрачность не трогаем — как `dim` в `buttons`.
    pub fn danger_line(&self) -> Rgba {
        Rgba { r: self.danger.r * 0.5, g: self.danger.g * 0.5, b: self.danger.b * 0.5, a: self.danger.a }
    }

    /// Цвета знака предмета: заливка, значок и внутренняя кромка, если она нужна —
    /// то же, что `Palette::mark` в `anvil-ui` (`theme.rs`):
    /// `None` — нейтральный знак (`raised` / `text` / рамка `border_strong`),
    /// акцентный — `fill` / `on_fill` акцента, а у `AMBER` в светлой теме тёмная
    /// кромка `black 89/255` (янтарь на светлом фоне иначе не виден).
    /// [`chips::mark_colors`](crate::chips::mark_colors) — делегат в этот метод.
    pub fn mark(&self, accent: Option<Accent>) -> (Rgba, Rgba, Option<Rgba>) {
        match accent {
            None => (self.raised, self.text, Some(self.border_strong)),
            Some(a) => {
                let s = a.swatch(self.dark);
                let edge = (!self.dark && a == Accent::AMBER).then(|| Rgba { r: 0.0, g: 0.0, b: 0.0, a: 89.0 / 255.0 });
                (s.fill, s.on_fill, edge)
            }
        }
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

/// Системные цвета темы ОС, из которых собирается контрастная палитра:
/// на Windows — `GetSysColor`, вне Windows — [`fallback_system_colors`].
/// Поля — те роли `COLOR_*`, что реально нужны токенам палитры.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SystemColors {
    /// `COLOR_WINDOW` — фон окна и полей.
    pub window: Rgba,
    /// `COLOR_WINDOWTEXT` — основной текст.
    pub window_text: Rgba,
    /// `COLOR_BTNFACE` — поверхности кнопок/панелей.
    pub btn_face: Rgba,
    /// `COLOR_HIGHLIGHT` — выделение: заливка акцента контрастной палитры.
    pub highlight: Rgba,
    /// `COLOR_HIGHLIGHTTEXT` — текст и значки поверх выделения.
    pub highlight_text: Rgba,
    /// `COLOR_MENU` — фон всплывающего слоя.
    pub menu: Rgba,
    /// `COLOR_MENUTEXT` — текст всплывающего слоя.
    pub menu_text: Rgba,
    /// `COLOR_GRAYTEXT` — приглушённый текст и рамки.
    pub gray_text: Rgba,
    /// `COLOR_BTNSHADOW` — тени и слабые рамки.
    pub btn_shadow: Rgba,
}

/// `COLORREF` Windows (`0x00BBGGRR`) в `Rgba`: красный — младший байт, синий — старший.
pub fn colorref_to_rgba(value: u32) -> Rgba {
    Rgba {
        r: (value & 0xFF) as f32 / 255.0,
        g: ((value >> 8) & 0xFF) as f32 / 255.0,
        b: ((value >> 16) & 0xFF) as f32 / 255.0,
        a: 1.0,
    }
}

/// Запасные системные цвета вне Windows (и для снимков/тестов): светлый —
/// белый/чёрный с синим выделением общих тем Windows, тёмный — чёрный/белый
/// с жёлтым выделением. Собраны так, что [`Palette::high_contrast_from`] на них
/// держит все пары ≥ 4.5:1 построением, а не надеждой на тему ОС.
pub fn fallback_system_colors(dark: bool) -> SystemColors {
    if dark {
        SystemColors {
            window: rgb(0x000000),
            window_text: rgb(0xFFFFFF),
            btn_face: rgb(0x000000),
            highlight: rgb(0xFFEA00),
            highlight_text: rgb(0x000000),
            menu: rgb(0x000000),
            menu_text: rgb(0xFFFFFF),
            gray_text: rgb(0xA6A6A6),
            btn_shadow: rgb(0x808080),
        }
    } else {
        SystemColors {
            window: rgb(0xFFFFFF),
            window_text: rgb(0x000000),
            btn_face: rgb(0xF0F0F0),
            highlight: rgb(0x0078D7),
            highlight_text: rgb(0xFFFFFF),
            menu: rgb(0xFFFFFF),
            menu_text: rgb(0x000000),
            gray_text: rgb(0x595959),
            btn_shadow: rgb(0x767676),
        }
    }
}

impl Palette {
    /// Контрастная палитра из системных цветов: токены — роли `COLOR_*`, а каждый
    /// текстовый цвет подтянут ([`ensure_contrast`]) до ≥ 4.5:1 к своим фонам,
    /// даже если тема ОС отдала серый текст или синее выделение на белом.
    /// Акцент настроек здесь не участвует: заливка — `COLOR_HIGHLIGHT` системы.
    pub fn high_contrast_from(sys: SystemColors, dark: bool) -> Palette {
        let hover = mix_toward(sys.btn_face, sys.window_text, 0.08);
        let popup_hover = mix_toward(sys.btn_face, sys.highlight, 0.18);
        let backgrounds = [sys.window, sys.btn_face, hover, sys.menu, popup_hover];
        let text = ensure_contrast(sys.window_text, &backgrounds, 4.5);
        let weak = ensure_contrast(sys.gray_text, &[sys.window, sys.btn_face, hover, popup_hover], 4.5);
        let card = sys.window;
        let on_accent = ensure_contrast(sys.highlight_text, &[sys.highlight], 4.5);
        let soft_accent = over(sys.highlight.opacity(if dark { 0.16 } else { 0.12 }), sys.btn_face);
        let accent_text = ensure_contrast(sys.highlight, &[sys.window, sys.btn_face, soft_accent], 4.5);
        // Статус: базовая семантика темы набора, подтянутая к карточке и её мягкой подложке.
        let status = |base: Rgba| {
            let mut color = ensure_contrast(base, &[card], 4.5);
            for _ in 0..3 {
                let probe = Palette { card, ..Palette::new(dark, Accent::BLUE) };
                let next = ensure_contrast(color, &[card, probe.badge_fill(color)], 4.5);
                if next == color {
                    break;
                }
                color = next;
            }
            color
        };
        Palette {
            dark,
            bg: sys.window,
            surface: sys.btn_face,
            card,
            raised: sys.btn_face,
            hover,
            border: ensure_contrast(sys.btn_shadow, &[sys.window], 3.0),
            border_strong: ensure_contrast(sys.window_text, &[sys.window], 3.0),
            field: sys.window,
            popup: sys.menu,
            popup_hover,
            text,
            weak,
            faint: sys.gray_text,
            accent: sys.highlight,
            on_accent,
            accent_text,
            success: status(if dark { rgb(0x4CC38A) } else { rgb(0x16703F) }),
            warning: status(if dark { rgb(0xE5B54A) } else { rgb(0x8F5F00) }),
            danger: status(if dark { rgb(0xF2676B) } else { rgb(0xC4303A) }),
        }
    }

    /// Контрастная палитра сейчас: живые системные цвета платформы — только когда
    /// высокий контраст включён в ОС ([`system_high_contrast`]); иначе (ручной
    /// контрастный выбор при обычном оформлении ОС, вне Windows всегда) —
    /// [`fallback_system_colors`] нужного исполнения. Иначе принудительная
    /// тёмная контрастная тема на светлой ОС показала бы светлую палитру с тёмным флагом.
    pub fn high_contrast(dark: bool) -> Palette {
        if system_high_contrast() {
            Palette::high_contrast_from(system_colors(dark), dark)
        } else {
            Palette::high_contrast_from(fallback_system_colors(dark), dark)
        }
    }
}

/// Системные цвета платформы: на Windows каждый по `GetSysColor`, вне Windows —
/// [`fallback_system_colors`] нужного исполнения.
pub fn system_colors(dark: bool) -> SystemColors {
    let _ = dark; // на Windows исполнение диктуют сами системные цвета, не флаг
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Gdi::*;
        // SAFETY: GetSysColor читает системный цвет по индексу, указателей не принимает.
        let get = |index: SYS_COLOR_INDEX| colorref_to_rgba(unsafe { GetSysColor(index) });
        SystemColors {
            window: get(COLOR_WINDOW),
            window_text: get(COLOR_WINDOWTEXT),
            btn_face: get(COLOR_BTNFACE),
            highlight: get(COLOR_HIGHLIGHT),
            highlight_text: get(COLOR_HIGHLIGHTTEXT),
            menu: get(COLOR_MENU),
            menu_text: get(COLOR_MENUTEXT),
            gray_text: get(COLOR_GRAYTEXT),
            btn_shadow: get(COLOR_BTNSHADOW),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = dark;
        fallback_system_colors(dark)
    }
}

/// Включён ли высокий контраст в ОС сейчас: на Windows — `SPI_GETHIGHCONTRAST`
/// (перечитывание не чаще раза в 3 с, как системное «меньше движения»),
/// вне Windows детектора нет — всегда `false` (ручной контраст от этого не зависит).
pub fn system_high_contrast() -> bool {
    system_high_contrast_inner(false)
}

/// То же без троттлинга — для явного «окно только что получило фокус».
pub fn system_high_contrast_now() -> bool {
    system_high_contrast_inner(true)
}

fn system_high_contrast_inner(force: bool) -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static CACHE: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = Instant::now();
    if !force
        && let Some((at, value)) = *cache
        && now.duration_since(at) < Duration::from_secs(3)
    {
        return value;
    }
    let value = read_system_high_contrast();
    *cache = Some((now, value));
    value
}

#[cfg(windows)]
fn read_system_high_contrast() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
    // HIGHCONTRASTW своими полями: windows-sys тип в этой сборке не нужен, раскладка Win32 стабильна.
    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        flags: u32,
        scheme: *const u16,
    }
    let mut info =
        HighContrastW { cb_size: std::mem::size_of::<HighContrastW>() as u32, flags: 0, scheme: std::ptr::null() };
    // SAFETY: pvparam — указатель на нашу структуру на стеке; схема (WCHAR*) системе только читается.
    let asked = unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cb_size, (&mut info as *mut HighContrastW).cast(), 0)
    };
    // HCF_HIGHCONTRASTON = 0x0000_0001.
    asked != 0 && info.flags & 0x0000_0001 != 0
}

#[cfg(not(windows))]
fn read_system_high_contrast() -> bool {
    false
}

/// Подмена палитры целиком (аналог `palette_override` в `anvil-ui`): пока задана,
/// [`current_palette`](crate::bootstrap::current_palette) и `palette_in` берут её
/// вместо темы/акцента/контраста настроек. Старше контрастной темы: контрастный
/// режим сам палитру не подменяет, а строит в `KitSettings::palette`.
struct PaletteOverrideState(Option<Palette>);

impl gpui::Global for PaletteOverrideState {}

/// Задать подмену палитры приложению (`None` — снять, вернуть палитру настроек).
pub fn set_palette_override(cx: &mut gpui::App, palette: Option<Palette>) {
    cx.set_global(PaletteOverrideState(palette));
}

/// Подмена палитры сейчас, если программа её задала.
pub fn palette_override(cx: &gpui::App) -> Option<Palette> {
    if cx.has_global::<PaletteOverrideState>() { cx.global::<PaletteOverrideState>().0 } else { None }
}

/// Итог с подменой: заданная подмена старше базовой палитры — та же строка,
/// которую зовут `current_palette`/`palette_in` в рендере.
pub fn with_palette_override(base: Palette, over: Option<Palette>) -> Palette {
    over.unwrap_or(base)
}

impl Palette {
    /// Палитра окна сейчас — аналог `Palette::of(ui)` в `anvil-ui`: палитра
    /// настроек приложения с подменой ([`set_palette_override`]) старше неё.
    /// Окно нужно рядом с `App` (тема окна), поэтому сигнатура — `(cx, window)`,
    /// как у [`current_palette`](crate::bootstrap::current_palette), в которую
    /// метод и делегирует.
    pub fn of(cx: &gpui::App, window: &gpui::Window) -> Palette {
        crate::bootstrap::current_palette(cx, window)
    }

    /// Палитра приложения сейчас без окна — аналог `Palette::of_ctx(ctx)` в
    /// `anvil-ui`: настройки приложения ([`KitSettings::palette_in`](crate::bootstrap::KitSettings::palette_in))
    /// с подменой старше настроек. Системную тему спрашивает у платформы;
    /// в рендере дешевле [`Palette::of`].
    pub fn of_ctx(cx: &gpui::App) -> Palette {
        crate::bootstrap::KitSettings::of(cx).palette_in(cx)
    }
}

/// Текущий акцент программы — аналог `accent(ctx)` в `anvil-ui`: акцент
/// настроек приложения ([`KitSettings::accent_value`](crate::bootstrap::KitSettings::accent_value));
/// настройки не поставлены — `BLUE`, как запасной акцент egui-набора.
pub fn accent(cx: &gpui::App) -> Accent {
    crate::bootstrap::KitSettings::of(cx).accent_value()
}

/// Сменить акцент на ходу — аналог `set_accent(ctx, ..)` в `anvil-ui`: пресет
/// набора ставится выбором ([`AccentChoice`]) и снимает произвольный акцент,
/// акцент вне шести пресетов едет как [`CustomAccent`] из своих заливок
/// (имя при этом становится `"Custom"`, заливки не меняются).
pub fn set_accent(cx: &mut gpui::App, accent: Accent) {
    crate::bootstrap::KitSettings::update(cx, |settings| match accent.choice() {
        Some(choice) => {
            settings.accent = choice;
            settings.custom_accent = None;
        }
        None => {
            settings.custom_accent = Some(CustomAccent::from_hex(hex_of(accent.dark.fill), hex_of(accent.light.fill)));
        }
    });
}

/// Переключить тему настроек приложения — аналог `choose(ctx, ..)` в `anvil-ui`:
/// тема пишется в настройки ([`KitSettings::theme`](crate::bootstrap::KitSettings)),
/// рендер перекрашивается по [`Palette::of`]/[`Palette::of_ctx`] на следующем кадре.
pub fn choose(cx: &mut gpui::App, choice: crate::types::ThemeChoice) {
    crate::bootstrap::KitSettings::update(cx, |settings| settings.theme = choice);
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

    /// Пары, которые обязан держать любой акцент (тот же список, что в
    /// `every_text_reads_on_its_background`, без янтарной кромки).
    fn accent_failures(p: &Palette, label: &str) -> Vec<String> {
        let pairs = [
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
            ("текст под курсором", p.text, p.hover),
            ("подпись под курсором", p.weak, p.hover),
            ("опасный пункт меню", p.danger, p.popup),
            ("пункт меню", p.text, p.popup),
            ("пункт меню под курсором", p.text, p.popup_hover),
            ("успех на карточке", p.success, p.card),
            ("внимание на карточке", p.warning, p.card),
            ("ошибка на подложке", p.danger, p.badge_fill(p.danger)),
            ("успех на подложке", p.success, p.badge_fill(p.success)),
            ("внимание на подложке", p.warning, p.badge_fill(p.warning)),
        ];
        pairs
            .iter()
            .filter(|(_, fg, bg)| contrast(*fg, *bg) < 4.5)
            .map(|(what, fg, bg)| format!("{label}: {what} — {:.2}:1", contrast(*fg, *bg)))
            .collect()
    }

    #[test]
    fn magenta_and_custom_accents_read_on_every_background() {
        let mut failures = Vec::new();
        let customs = [
            ("MAGENTA", Accent::MAGENTA),
            ("custom-magenta", CustomAccent::magenta().accent()),
            ("custom-orange", CustomAccent::from_hex(0xFF8800, 0xFF8800).accent()),
            ("custom-pale", CustomAccent::from_hex(0xE8E8E8, 0xE8E8E8).accent()),
            ("custom-deep", CustomAccent::from_hex(0x123456, 0x123456).accent()),
        ];
        for (label, accent) in customs {
            for dark in [true, false] {
                failures.extend(accent_failures(&Palette::new(dark, accent), label));
            }
        }
        assert!(failures.is_empty(), "произвольный акцент ниже 4.5:1:\n{}", failures.join("\n"));
    }

    #[test]
    fn high_contrast_palettes_read_on_every_background() {
        let mut failures = Vec::new();
        for dark in [true, false] {
            // Запасной вариант и «чужие» системные цвета обеих тем Windows HC.
            failures
                .extend(accent_failures(&Palette::high_contrast_from(fallback_system_colors(dark), dark), "fallback"));
            failures.extend(accent_failures(&Palette::high_contrast(dark), "system"));
            let foreign = if dark {
                SystemColors {
                    window: rgb(0x000000),
                    window_text: rgb(0xFFFFFF),
                    btn_face: rgb(0x000000),
                    highlight: rgb(0xFFFF00),
                    highlight_text: rgb(0x000000),
                    menu: rgb(0x000000),
                    menu_text: rgb(0xFFFFFF),
                    gray_text: rgb(0x808080),
                    btn_shadow: rgb(0x808080),
                }
            } else {
                SystemColors {
                    window: rgb(0xFFFFFF),
                    window_text: rgb(0x000000),
                    btn_face: rgb(0xFFFFFF),
                    highlight: rgb(0x0078D7),
                    highlight_text: rgb(0xFFFFFF),
                    menu: rgb(0xFFFFFF),
                    menu_text: rgb(0x000000),
                    gray_text: rgb(0x808080),
                    btn_shadow: rgb(0x808080),
                }
            };
            failures.extend(accent_failures(&Palette::high_contrast_from(foreign, dark), "foreign"));
        }
        assert!(failures.is_empty(), "высокий контраст ниже 4.5:1:\n{}", failures.join("\n"));
    }

    /// `danger_line` и `mark` — паритет с `anvil-ui::theme`: рамка Danger —
    /// красный ×0.5 по каналам; нейтральный знак и янтарная кромка в светлой теме.
    #[test]
    fn danger_line_and_mark_match_egui_kit() {
        for dark in [true, false] {
            let p = Palette::new(dark, Accent::BLUE);
            let line = p.danger_line();
            assert!(
                (line.r - p.danger.r * 0.5).abs() < 1e-6
                    && (line.g - p.danger.g * 0.5).abs() < 1e-6
                    && (line.b - p.danger.b * 0.5).abs() < 1e-6
                    && (line.a - p.danger.a).abs() < 1e-6,
                "dark {dark}: каналы ×0.5, прозрачность прежняя"
            );
            assert_eq!(p.mark(None), (p.raised, p.text, Some(p.border_strong)), "dark {dark}");
            let violet = p.mark(Some(Accent::VIOLET));
            assert_eq!(violet, (Accent::VIOLET.swatch(dark).fill, Accent::VIOLET.swatch(dark).on_fill, None));
            let amber = p.mark(Some(Accent::AMBER));
            if dark {
                assert_eq!(amber.2, None, "в тёмной теме янтарной кромки нет");
            } else {
                let edge = amber.2.expect("у янтаря в светлой теме есть кромка");
                assert_eq!((edge.r, edge.g, edge.b), (0.0, 0.0, 0.0));
                assert!(((edge.a * 255.0).round() as u32) == 89, "кромка — black 89/255");
            }
        }
        // chips::mark_colors — тот же расчёт одним делегатом в Palette::mark.
        let p = Palette::new(false, Accent::BLUE);
        assert_eq!(crate::chips::mark_colors(&p, Some(Accent::TEAL)), p.mark(Some(Accent::TEAL)));
    }

    /// Глобалы для программ-мигрантов с egui: `accent`/`set_accent`/`choose` и
    /// `Palette::of_ctx` живут на тех же настройках приложения, подмена старше.
    #[gpui::test]
    fn accent_theme_and_palette_globals_follow_settings(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            assert_eq!(accent(app), Accent::BLUE, "без настроек — запасной синий, как в anvil-ui");
            set_accent(app, Accent::AMBER);
            assert_eq!(accent(app), Accent::AMBER);
            assert_eq!(crate::bootstrap::KitSettings::of(app).accent, AccentChoice::Amber);
            assert_eq!(crate::bootstrap::KitSettings::of(app).custom_accent, None);
            // Акцент вне пресетов едет произвольным, заливки сохраняются.
            set_accent(app, Accent::MAGENTA);
            assert_eq!(crate::bootstrap::KitSettings::of(app).custom_accent, Some(CustomAccent::magenta()));
            assert_eq!(hex_of(accent(app).dark.fill), 0xFF00FF);
            assert_eq!(hex_of(accent(app).light.fill), 0xC000C0);
            choose(app, crate::types::ThemeChoice::Dark);
            assert_eq!(crate::bootstrap::KitSettings::of(app).theme, crate::types::ThemeChoice::Dark);
            // Подмена палитры старше настроек и в Palette::of_ctx.
            let custom = Palette { bg: rgb(0x010203), ..Palette::new(true, Accent::BLUE) };
            set_palette_override(app, Some(custom));
            assert_eq!(hex_of(Palette::of_ctx(app).bg), 0x010203);
            set_palette_override(app, None);
            let via_of_ctx = Palette::of_ctx(app);
            let via_settings = crate::bootstrap::KitSettings::of(app).palette_in(app);
            assert_eq!(
                (via_of_ctx.dark, hex_of(via_of_ctx.bg), hex_of(via_of_ctx.accent)),
                (via_settings.dark, hex_of(via_settings.bg), hex_of(via_settings.accent))
            );
        });
    }

    #[test]
    fn palette_override_wins_over_base() {
        let base = Palette::new(false, Accent::BLUE);
        let marked = Palette { bg: rgb(0x010203), ..Palette::high_contrast_from(fallback_system_colors(true), true) };
        assert_eq!(hex_of(with_palette_override(base, Some(marked)).bg), 0x010203);
        assert_eq!(hex_of(with_palette_override(base, None).bg), hex_of(base.bg), "без подмены — базовая");
    }

    #[test]
    fn colorref_converts_bgrr_to_rgb() {
        // COLORREF — 0x00BBGGRR: красный в младшем байте. Синий #0078D7 приходит как 0x00D77800,
        // жёлтый #FFEA00 — как 0x0000EAFF; прямая трактовка как 0xRRGGBB меняла бы R и B местами.
        assert_eq!(hex_of(colorref_to_rgba(0x00D7_7800)), 0x0078D7);
        assert_eq!(hex_of(colorref_to_rgba(0x0000_EAFF)), 0xFFEA00);
        assert_eq!(hex_of(colorref_to_rgba(0x00FF_FFFF)), 0xFFFFFF);
        assert_eq!(hex_of(colorref_to_rgba(0x0000_0000)), 0x000000);
    }

    #[test]
    fn ensure_contrast_pulls_toward_the_far_endpoint() {
        // Серый на белом не читается — подтянется к чёрному до 4.5:1; проходящий не трогается.
        let pulled = ensure_contrast(rgb(0x808080), &[rgb(0xFFFFFF)], 4.5);
        assert!(contrast(pulled, rgb(0xFFFFFF)) >= 4.5);
        assert_eq!(hex_of(ensure_contrast(rgb(0x000000), &[rgb(0xFFFFFF)], 4.5)), 0x000000);
        assert!(contrast_ratio(rgb(0x000000), rgb(0xFFFFFF)) > 20.0);
        assert_eq!(luminance(rgb(0x000000)), 0.0);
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
