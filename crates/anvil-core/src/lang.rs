//! Язык интерфейса: выбор программы и язык системы.
//!
//! egui-набор (`anvil_ui::lang`) держит своё зеркало для контекста окна; ядро знает
//! только значение. Ключ перевода — русская строка, как у набора и у программ.

/// Выбранный язык интерфейса.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Ru,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Ru];

    /// Название языка на нём самом — так его узнают, даже не понимая текущего.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Ru => "Русский",
        }
    }

    pub fn is_english(self) -> bool {
        self == Lang::En
    }
}

/// Язык интерфейса системы: русский, если система по-русски, иначе английский.
/// ОС спрашивает `anvil-platform`; здесь остаётся только выбор между своими языками.
pub fn system_language() -> Lang {
    if anvil_platform::system_is_russian() { Lang::Ru } else { Lang::En }
}
