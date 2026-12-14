//! Главные разделы окна командного центра — одни на обе оболочки.

/// Раздел окна.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Deck,
    Forge,
    Settings,
}

impl Section {
    pub const ALL: [Section; 3] = [Section::Deck, Section::Forge, Section::Settings];

    /// Название по текущему языку ядра (`i18n::set` зовёт оболочка при смене языка).
    pub fn title(self) -> &'static str {
        match self {
            Section::Deck => crate::i18n::t("Пульт"),
            Section::Forge => crate::i18n::t("Кузница"),
            Section::Settings => crate::i18n::t("Настройки"),
        }
    }
}
