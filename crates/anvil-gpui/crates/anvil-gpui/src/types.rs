//! Основные типы набора, не привязанные к конкретному виджету:
//! выбор темы, смысловой тон и вид кнопки. Цвета им даёт [`crate::palette`].

/// Какую тему показывать: как в системе, светлую или тёмную.
///
/// По умолчанию — [`System`](ThemeChoice::System): набор сам читает системную тему
/// через GPUI 0.3 (`WindowAppearance`, [`system_dark`]) — отдельный ридер реестра
/// не нужен. Явный выбор (`Light`/`Dark`) старше системного всегда: смена темы
/// системы на него не действует (см. [`observe_system_theme`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum ThemeChoice {
    /// Как в системе: тему сообщает GPUI ([`system_dark`], [`ThemeChoice::is_dark_in_window`]).
    #[default]
    System,
    /// Всегда светлая.
    Light,
    /// Всегда тёмная.
    Dark,
}

/// Тёмная ли тема у этого вида окна GPUI (`Dark`/`VibrantDark` — тёмные).
pub fn appearance_is_dark(appearance: gpui::WindowAppearance) -> bool {
    use gpui::WindowAppearance;
    matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark)
}

/// Системная тема сейчас: тёмная или светлая.
///
/// GPUI 0.3 тему системы приложению сообщает: на Windows платформа читает её
/// из WinRT `UISettings.GetColorValue(Foreground)` и шлёт смену по событию
/// смены цвета; на Linux — из xdg-desktop-portal `ColorScheme`, на macOS —
/// из нативного `NSAppearance`. Ничего не пишет и настроек ОС не меняет.
/// Вызов на Windows обращается к WinRT каждый раз — в рендере дешевле
/// [`ThemeChoice::is_dark_in_window`] (кэш внешнего вида окна).
pub fn system_dark(cx: &gpui::App) -> bool {
    appearance_is_dark(cx.window_appearance())
}

/// Подписка на смену системной темы: единственный наблюдатель, который нужен
/// программе со стартом по умолчанию ([`ThemeChoice::System`]).
///
/// Регистрируется один раз (подписку держит состояние вида, как
/// `observe_window_activation` в примерах); при смене системной темы GPUI
/// зовёт колбэк только пока выбор — `System`: явная тема (`Light`/`Dark`)
/// старше системной, лишней перерисовки бессмысленна. Колбэк зовёт
/// `cx.notify()` — вид перечитывает тему через
/// [`ThemeChoice::is_dark_in_window`].
pub fn observe_system_theme<T: 'static>(
    cx: &mut gpui::Context<T>,
    window: &mut gpui::Window,
    choice_of: impl Fn(&T) -> ThemeChoice + 'static,
) -> gpui::Subscription {
    cx.observe_window_appearance(window, move |this, _window, cx| {
        if choice_of(this).follows_system() {
            cx.notify();
        }
    })
}

impl ThemeChoice {
    /// Тёмная ли тема сейчас: для `System` решает переданное системное значение.
    /// Чистое разрешение без GPUI — для мест, где системное значение уже есть.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeChoice::System => system_dark,
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
        }
    }

    /// Тёмная ли тема сейчас в приложении: для `System` — [`system_dark`].
    /// Явный выбор старше системного.
    pub fn is_dark_in(self, cx: &gpui::App) -> bool {
        self.is_dark(system_dark(cx))
    }

    /// Тёмная ли тема сейчас в окне: для `System` — кэшированный внешний вид
    /// окна (обновляется платформой при смене системной темы). Для рендера.
    pub fn is_dark_in_window(self, window: &gpui::Window) -> bool {
        self.is_dark(appearance_is_dark(window.appearance()))
    }

    /// Следует ли этот выбор за системной темой (только `System`).
    pub fn follows_system(self) -> bool {
        self == ThemeChoice::System
    }

    /// Явный выбор (не `System`): им пользуются сегменты «Светлая/Тёмная».
    pub fn set_dark(self, dark: bool) -> ThemeChoice {
        if dark { ThemeChoice::Dark } else { ThemeChoice::Light }
    }
}

/// Какую контрастность показывать: как в системе, обычную или высокий контраст —
/// в светлом или тёмном исполнении либо следуя системной светлоте/темноте.
///
/// Пара к [`ThemeChoice`], а не его новые варианты: существующие сопоставления
/// по `ThemeChoice` у потребителей продолжают компилироваться. По умолчанию —
/// [`System`](ContrastChoice::System): высокий контраст включается сам, когда его
/// включила ОС (на Windows — `SPI_GETHIGHCONTRAST`, вне Windows детектор молчит,
/// и системный выбор означает обычную тему). Ручные варианты старше системного
/// значения: `HighContrastLight`/`HighContrastDark` не зависят ни от темы ОС, ни
/// от [`ThemeChoice`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum ContrastChoice {
    /// Как в системе: высокий контраст — только когда его включила ОС, иначе обычная тема.
    #[default]
    System,
    /// Никогда не высокий контраст, даже если ОС его включила.
    Normal,
    /// Высокий контраст со светлостью/темнотой системы (решает [`ThemeChoice`]).
    HighContrast,
    /// Высокий контраст всегда светлый.
    HighContrastLight,
    /// Высокий контраст всегда тёмный.
    HighContrastDark,
}

/// Итог разрешения темы и контраста: обычная светлая/тёмная или контрастная в том же исполнении.
///
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ThemeKind {
    Light,
    Dark,
    HighContrastLight,
    HighContrastDark,
}

impl ThemeKind {
    /// Тёмное ли это исполнение (контрастное тёмное — да, контрастное светлое — нет).
    pub fn is_dark(self) -> bool {
        matches!(self, ThemeKind::Dark | ThemeKind::HighContrastDark)
    }

    /// Контрастное ли это исполнение.
    pub fn is_high_contrast(self) -> bool {
        matches!(self, ThemeKind::HighContrastLight | ThemeKind::HighContrastDark)
    }
}

impl ContrastChoice {
    /// Все выборы в порядке показа сегментами: система, обычный, контраст, контраст светлый, контраст тёмный.
    pub const ALL: [ContrastChoice; 5] = [
        ContrastChoice::System,
        ContrastChoice::Normal,
        ContrastChoice::HighContrast,
        ContrastChoice::HighContrastLight,
        ContrastChoice::HighContrastDark,
    ];

    /// Итоговая тема: `system_dark` — системная (или уже разрешённая [`ThemeChoice`]) светлоте/темноте,
    /// `system_high_contrast` — включён ли высокий контраст в ОС сейчас.
    pub fn resolve(self, system_dark: bool, system_high_contrast: bool) -> ThemeKind {
        match self {
            ContrastChoice::System => {
                if system_high_contrast {
                    dark_or_light(system_dark, ThemeKind::HighContrastDark, ThemeKind::HighContrastLight)
                } else {
                    dark_or_light(system_dark, ThemeKind::Dark, ThemeKind::Light)
                }
            }
            ContrastChoice::Normal => dark_or_light(system_dark, ThemeKind::Dark, ThemeKind::Light),
            ContrastChoice::HighContrast => {
                dark_or_light(system_dark, ThemeKind::HighContrastDark, ThemeKind::HighContrastLight)
            }
            ContrastChoice::HighContrastLight => ThemeKind::HighContrastLight,
            ContrastChoice::HighContrastDark => ThemeKind::HighContrastDark,
        }
    }

    /// Включён ли высокий контраст при этом выборе и системном флаге ОС.
    pub fn is_high_contrast(self, system_high_contrast: bool) -> bool {
        self.resolve(false, system_high_contrast).is_high_contrast()
    }

    /// Тёмное ли исполнение при этом выборе (контрастные ручные варианты решают сами).
    pub fn is_dark(self, system_dark: bool, system_high_contrast: bool) -> bool {
        self.resolve(system_dark, system_high_contrast).is_dark()
    }

    /// Следует ли выбор за системой: `System` — за флагом контраста ОС, `HighContrast` — за системной
    /// светлостью/темнотой. Подписка на смену системной темы перерисовывает вид при обоих.
    pub fn follows_system(self) -> bool {
        matches!(self, ContrastChoice::System | ContrastChoice::HighContrast)
    }

    /// Ручной ли выбор (не следует за системой): им пользуются сегменты «Обычный/Контраст светлый/…».
    pub fn is_manual(self) -> bool {
        !self.follows_system()
    }
}

fn dark_or_light(dark: bool, dark_kind: ThemeKind, light_kind: ThemeKind) -> ThemeKind {
    if dark { dark_kind } else { light_kind }
}

/// Смысловой тон: нейтральный, акцентный или статус. Цвет никогда не бывает
/// единственным носителем смысла — рядом всегда текст или значок.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Tone {
    /// Версия, счётчик, нейтральное состояние.
    #[default]
    Neutral,
    /// Новое, доступное обновление, выбранное.
    Accent,
    /// Готово, пройдено, запущено.
    Success,
    /// Требует внимания, есть правки.
    Warning,
    /// Ошибка, опасно, необратимо.
    Danger,
}

/// Вид кнопки. На экране одна главная (`Primary`), остальные — обычные или тихие.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Kind {
    /// Главное действие экрана, заливка акцентом.
    Primary,
    /// Обычные действия.
    #[default]
    Secondary,
    /// Второстепенное, без фона до наведения.
    Ghost,
    /// Необратимое; всегда ведёт к подтверждению.
    Danger,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_choice_resolves_system() {
        assert!(ThemeChoice::System.is_dark(true));
        assert!(!ThemeChoice::System.is_dark(false));
        assert!(!ThemeChoice::Light.is_dark(true));
        assert!(ThemeChoice::Dark.is_dark(false));
        assert_eq!(ThemeChoice::Light.set_dark(true), ThemeChoice::Dark);
        assert_eq!(ThemeChoice::Dark.set_dark(false), ThemeChoice::Light);
    }

    #[test]
    fn theme_choice_default_is_system() {
        assert_eq!(ThemeChoice::default(), ThemeChoice::System);
        assert!(ThemeChoice::default().follows_system());
    }

    #[test]
    fn explicit_choice_wins_over_system() {
        // Явный выбор старше системного в обе стороны.
        for system_dark in [true, false] {
            assert!(!ThemeChoice::Light.is_dark(system_dark));
            assert!(ThemeChoice::Dark.is_dark(system_dark));
            assert!(!ThemeChoice::Light.follows_system());
            assert!(!ThemeChoice::Dark.follows_system());
        }
        assert!(ThemeChoice::System.follows_system());
    }

    #[test]
    fn appearance_dark_variants() {
        use gpui::WindowAppearance;
        assert!(appearance_is_dark(WindowAppearance::Dark));
        assert!(appearance_is_dark(WindowAppearance::VibrantDark));
        assert!(!appearance_is_dark(WindowAppearance::Light));
        assert!(!appearance_is_dark(WindowAppearance::VibrantLight));
        // Разрешение через вид: System следует виду, явное — нет.
        assert!(ThemeChoice::System.is_dark(appearance_is_dark(WindowAppearance::Dark)));
        assert!(!ThemeChoice::System.is_dark(appearance_is_dark(WindowAppearance::Light)));
        assert!(ThemeChoice::Dark.is_dark(appearance_is_dark(WindowAppearance::Light)));
        assert!(!ThemeChoice::Light.is_dark(appearance_is_dark(WindowAppearance::Dark)));
    }

    #[test]
    fn contrast_choice_resolves_against_system() {
        // System: контраст — только когда ОС его включила; светлоте следует за системой.
        assert_eq!(ContrastChoice::System.resolve(true, false), ThemeKind::Dark);
        assert_eq!(ContrastChoice::System.resolve(false, false), ThemeKind::Light);
        assert_eq!(ContrastChoice::System.resolve(true, true), ThemeKind::HighContrastDark);
        assert_eq!(ContrastChoice::System.resolve(false, true), ThemeKind::HighContrastLight);
        // Normal старше системного флага контраста.
        assert_eq!(ContrastChoice::Normal.resolve(true, true), ThemeKind::Dark);
        assert_eq!(ContrastChoice::Normal.resolve(false, true), ThemeKind::Light);
        // HighContrast всегда контрастный, светлоте — системная.
        assert_eq!(ContrastChoice::HighContrast.resolve(true, false), ThemeKind::HighContrastDark);
        assert_eq!(ContrastChoice::HighContrast.resolve(false, false), ThemeKind::HighContrastLight);
        // Ручные контрастные старше и системного флага, и системной светлоте.
        for system_dark in [true, false] {
            for system_hc in [true, false] {
                assert_eq!(
                    ContrastChoice::HighContrastLight.resolve(system_dark, system_hc),
                    ThemeKind::HighContrastLight
                );
                assert_eq!(
                    ContrastChoice::HighContrastDark.resolve(system_dark, system_hc),
                    ThemeKind::HighContrastDark
                );
            }
        }
    }

    #[test]
    fn contrast_choice_predicates_and_default() {
        assert_eq!(ContrastChoice::default(), ContrastChoice::System);
        assert!(ContrastChoice::System.follows_system());
        assert!(ContrastChoice::HighContrast.follows_system());
        assert!(!ContrastChoice::Normal.follows_system());
        assert!(ContrastChoice::HighContrastLight.is_manual());
        assert!(ContrastChoice::HighContrastDark.is_high_contrast(false));
        assert!(!ContrastChoice::HighContrastLight.is_dark(true, true));
        assert!(ContrastChoice::HighContrastDark.is_dark(false, false));
        assert!(!ContrastChoice::System.is_high_contrast(false));
        assert!(ContrastChoice::System.is_high_contrast(true));
        assert!(ThemeKind::HighContrastDark.is_dark());
        assert!(!ThemeKind::Light.is_high_contrast());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn contrast_choice_serde_is_lowercase() {
        for (choice, json) in [
            (ContrastChoice::System, "\"system\""),
            (ContrastChoice::Normal, "\"normal\""),
            (ContrastChoice::HighContrast, "\"highcontrast\""),
            (ContrastChoice::HighContrastLight, "\"highcontrastlight\""),
            (ContrastChoice::HighContrastDark, "\"highcontrastdark\""),
        ] {
            assert_eq!(serde_json::to_string(&choice).unwrap(), json);
            assert_eq!(serde_json::from_str::<ContrastChoice>(json).unwrap(), choice);
        }
    }
}
