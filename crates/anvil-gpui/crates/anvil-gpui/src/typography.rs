//! Типографика: шрифты и шкала текста. Числа — `docs/STYLE.md` §3.
//! Полужирный — только заголовки, главная кнопка, бейджи и выбранный пункт;
//! в основном тексте его нет.
//!
//! Шрифтовых файлов набор не несёт: семейства находит сама платформа
//! (DirectWrite в Windows, fontdb/cosmic-text в Linux), регистрировать
//! ничего не надо. Цепочки [`FONT_UI_FALLBACKS`] и [`FONT_MONO_FALLBACKS`] —
//! глифовый fallback (`Font.fallbacks`): семейства, которых на машине нет,
//! пропускаются, а платформа добавляет свой системный fallback после наших
//! (в Windows `generate_font_fallbacks` дописывает `GetSystemFontFallback`).
//! Подмену отсутствующего самого семейства GPUI делает своим стеком
//! (`TextSystem::fallback_font_stack`), наши цепочки её не заменяют.

use gpui::{Font, FontFallbacks, FontWeight, Pixels};

/// Интерфейсный шрифт.
pub const FONT_UI: &str = "Segoe UI";
/// Полужирный интерфейс: отдельное семейство в egui-наборе (`docs/STYLE.md` §3.1);
/// в GPUI полужирность роли несёт вес (`FontWeight::SEMIBOLD`) на семействе [`FONT_UI`],
/// а эта константа — имя семейства из документа для мест, где нужен именно шрифт.
pub const FONT_UI_SEMIBOLD: &str = "Segoe UI Semibold";
/// Моноширинный: хеш, путь, версия, команда.
pub const FONT_MONO: &str = "Cascadia Mono";
/// Запасной моноширинный.
pub const FONT_MONO_FALLBACK: &str = "Consolas";
/// Запасной для полужирного интерфейса (`docs/STYLE.md` §3.1: `Segoe UI Bold`).
pub const FONT_UI_BOLD: &str = "Segoe UI Bold";

/// Цепочка fallback интерфейсного шрифта после [`FONT_UI`], по порядку.
/// Кириллицу держат Arial, Noto Sans и DejaVu Sans; Helvetica — последнее
/// средство для macOS (латиница). Отсутствующие семейства пропускаются.
pub const FONT_UI_FALLBACKS: &[&str] = &["Arial", FONT_UI_BOLD, "Noto Sans", "DejaVu Sans", "Helvetica"];

/// Цепочка fallback моноширинного после [`FONT_MONO`], по порядку; все
/// семейства цепочки содержат кириллицу.
pub const FONT_MONO_FALLBACKS: &[&str] =
    &[FONT_MONO_FALLBACK, "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono", "Courier New"];

/// Fallback-цепочка роли по её семейству.
fn fallbacks_for_family(family: &str) -> FontFallbacks {
    let chain = if family == FONT_MONO { FONT_MONO_FALLBACKS } else { FONT_UI_FALLBACKS };
    FontFallbacks::from_fonts(chain.iter().map(|name| (*name).to_owned()).collect())
}

/// Роль текста: размер, семейство, вес и разрядка одним значением.
///
/// Компонент применяет роль целиком (`font()`, `size_px()`), а не собирает
/// размер и шрифт по отдельности в каждом месте.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Role {
    /// Размер, px.
    pub size: f32,
    /// Семейство шрифта.
    pub family: &'static str,
    /// Полужирное начертание.
    pub semibold: bool,
    /// Разрядка, px между буквами (только у подписи раздела).
    pub tracking: f32,
}

impl Role {
    /// Обычная роль интерфейсным шрифтом.
    pub const fn new(size: f32) -> Role {
        Role { size, family: FONT_UI, semibold: false, tracking: 0.0 }
    }

    /// Полужирная роль интерфейсным шрифтом.
    pub const fn semibold(size: f32) -> Role {
        Role { size, family: FONT_UI, semibold: true, tracking: 0.0 }
    }

    /// Моноширинная роль.
    pub const fn mono(size: f32) -> Role {
        Role { size, family: FONT_MONO, semibold: false, tracking: 0.0 }
    }

    /// Размер роли в пикселях GPUI.
    pub fn size_px(self) -> Pixels {
        gpui::px(self.size)
    }

    /// Вес роли: Semibold полужирным ролям, обычный остальным.
    pub fn weight(self) -> FontWeight {
        if self.semibold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }
    }

    /// Шрифт роли целиком (семейство, вес и fallback-цепочка); полужирное
    /// семейство не требуется — вес несёт `FontWeight`, как принято в GPUI.
    pub fn font(self) -> Font {
        let mut font = gpui::font(self.family);
        font.weight = self.weight();
        font.fallbacks = Some(fallbacks_for_family(self.family));
        font
    }
}

/// Имя полужирного семейства egui-набора (`theme::SEMIBOLD = "semibold"`) —
/// алиас [`FONT_UI_SEMIBOLD`] для программ-мигрантов: в GPUI полужирность
/// несёт вес роли ([`Role::semibold`]), а имя остаётся документальным.
pub const SEMIBOLD: &str = FONT_UI_SEMIBOLD;

/// Полужирная роль заданного размера — аналог `semibold(size) -> FontId`
/// в `anvil-ui::theme`: там функция собирала `FontId` полужирным семейством,
/// здесь — [`Role::semibold`], чей шрифт несёт `FontWeight::SEMIBOLD`.
pub fn semibold(size: f32) -> Role {
    Role::semibold(size)
}

/// Интерфейсный шрифт без размера: обычный или полужирный, с fallback-цепочкой.
pub fn ui_font(semibold: bool) -> Font {
    let mut font = gpui::font(FONT_UI);
    font.weight = if semibold { FontWeight::SEMIBOLD } else { FontWeight::NORMAL };
    font.fallbacks = Some(fallbacks_for_family(FONT_UI));
    font
}

/// Моноширинный шрифт без размера, с fallback-цепочкой.
pub fn mono_font() -> Font {
    let mut font = gpui::font(FONT_MONO);
    font.fallbacks = Some(fallbacks_for_family(FONT_MONO));
    font
}

/// Заголовок экрана, 24 полужирным.
pub const SCREEN_TITLE: Role = Role::semibold(24.0);
/// Заголовок диалога, 17 полужирным.
pub const DIALOG_TITLE: Role = Role::semibold(17.0);
/// Заголовок карточки, 14.5 полужирным.
pub const CARD_TITLE: Role = Role::semibold(14.5);
/// Основной текст и кнопки, 14 обычным.
pub const BODY: Role = Role::new(14.0);
/// Пояснение, 13 обычным.
pub const NOTE: Role = Role::new(13.0);
/// Моноширинный: хеш, путь, версия, команда, 12.5.
pub const MONO: Role = Role::mono(12.5);
/// Мелкое, 12 обычным.
pub const SMALL: Role = Role::new(12.0);
/// Подпись раздела, 11 полужирным заглавными с разрядкой 0.8.
pub const SECTION_LABEL: Role = Role { size: 11.0, family: FONT_UI, semibold: true, tracking: 0.8 };

#[cfg(test)]
mod tests {
    use super::*;

    // Тест именно закрепляет константы шкалы, поэтому const-условия здесь уместны.
    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn scale_matches_style() {
        assert_eq!(SCREEN_TITLE.size, 24.0);
        assert_eq!(DIALOG_TITLE.size, 17.0);
        assert_eq!(CARD_TITLE.size, 14.5);
        assert_eq!(BODY.size, 14.0);
        assert_eq!(NOTE.size, 13.0);
        assert_eq!(MONO.size, 12.5);
        assert_eq!(SMALL.size, 12.0);
        assert_eq!(SECTION_LABEL.size, 11.0);
        assert_eq!(SECTION_LABEL.tracking, 0.8);
        assert!(SCREEN_TITLE.semibold && CARD_TITLE.semibold && SECTION_LABEL.semibold);
        assert!(!BODY.semibold && !NOTE.semibold && !MONO.semibold);
        assert_eq!(MONO.family, FONT_MONO);
        assert_eq!(BODY.weight(), FontWeight::NORMAL);
        assert_eq!(SCREEN_TITLE.weight(), FontWeight::SEMIBOLD);
        assert_eq!(BODY.font().family.as_ref(), FONT_UI);
        assert_eq!(MONO.font().weight, FontWeight::NORMAL);
    }

    fn fallback_names(font: &Font) -> Vec<String> {
        font.fallbacks.as_ref().expect("у шрифта набора есть fallback-цепочка").fallback_list().to_owned()
    }

    fn owned(chain: &[&str]) -> Vec<String> {
        chain.iter().map(|name| (*name).to_owned()).collect()
    }

    /// Свободная `semibold(size)` из egui-набора: та же роль, что `Role::semibold`.
    #[test]
    fn free_semibold_matches_role() {
        assert_eq!(SEMIBOLD, FONT_UI_SEMIBOLD);
        assert_eq!(semibold(20.0), Role::semibold(20.0));
        assert_eq!(semibold(20.0).weight(), FontWeight::SEMIBOLD);
        assert_eq!(semibold(14.0).font().weight, FontWeight::SEMIBOLD);
    }

    /// Цепочки из констант доходят до `Font` ролей и хелперов без потерь.
    #[test]
    fn fallback_chains_are_wired_into_fonts() {
        assert_eq!(fallback_names(&BODY.font()), owned(FONT_UI_FALLBACKS));
        assert_eq!(fallback_names(&SCREEN_TITLE.font()), owned(FONT_UI_FALLBACKS));
        assert_eq!(fallback_names(&MONO.font()), owned(FONT_MONO_FALLBACKS));
        assert_eq!(fallback_names(&ui_font(false)), owned(FONT_UI_FALLBACKS));
        assert_eq!(fallback_names(&ui_font(true)), owned(FONT_UI_FALLBACKS));
        assert_eq!(fallback_names(&mono_font()), owned(FONT_MONO_FALLBACKS));
        assert_eq!(ui_font(true).weight, FontWeight::SEMIBOLD);
        assert_eq!(ui_font(false).weight, FontWeight::NORMAL);
        assert_eq!(mono_font().family.as_ref(), FONT_MONO);
        assert_eq!(FONT_MONO_FALLBACKS[0], FONT_MONO_FALLBACK);
    }

    /// В обеих цепочках есть семейства с кириллицей — глифы, которых нет в
    /// основном семействе, не останутся пустыми.
    #[test]
    fn fallback_chains_cover_cyrillic() {
        for family in ["Arial", "Noto Sans", "DejaVu Sans"] {
            assert!(FONT_UI_FALLBACKS.contains(&family), "в UI-цепочке нет {family}");
        }
        for family in ["Consolas", "DejaVu Sans Mono", "Noto Sans Mono", "Liberation Mono"] {
            assert!(FONT_MONO_FALLBACKS.contains(&family), "в моно-цепочке нет {family}");
        }
    }

    /// Семейства и запасные из §3.1 описаны в `docs/STYLE.md` — чтобы таблица не отставала от кода.
    #[test]
    fn families_are_documented_in_style() {
        let doc = include_str!("../../../../../docs/STYLE.md");
        let section = doc.split("### 3.1.").nth(1).expect("в STYLE.md нет §3.1").split("### 3.2.").next().unwrap();
        for family in
            [FONT_UI, FONT_UI_SEMIBOLD, FONT_UI_BOLD, FONT_MONO, FONT_MONO_FALLBACK, "Noto Sans", "DejaVu Sans Mono"]
        {
            assert!(section.contains(family), "в STYLE.md §3.1 нет семейства {family}");
        }
    }
}
