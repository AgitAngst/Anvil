//! Основные типы набора, не привязанные к конкретному виджету:
//! выбор темы, смысловой тон и вид кнопки. Цвета им даёт [`crate::palette`].

/// Какую тему показывать: как в системе, светлую или тёмную.
///
/// Системное значение (`system_dark`) определяет программа: GPUI 0.3.0 тему
/// системы приложению не сообщает.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum ThemeChoice {
    /// Как в системе (задаёт программа через `is_dark`).
    #[default]
    System,
    /// Всегда светлая.
    Light,
    /// Всегда тёмная.
    Dark,
}

impl ThemeChoice {
    /// Тёмная ли тема сейчас: для `System` решает переданное системное значение.
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            ThemeChoice::System => system_dark,
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
        }
    }

    /// Явный выбор (не `System`): им пользуются сегменты «Светлая/Тёмная».
    pub fn set_dark(self, dark: bool) -> ThemeChoice {
        if dark { ThemeChoice::Dark } else { ThemeChoice::Light }
    }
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
}
