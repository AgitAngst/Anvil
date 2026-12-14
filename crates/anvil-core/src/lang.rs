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
pub fn system_language() -> Lang {
    #[cfg(windows)]
    {
        // Младшие 10 бит LANGID — основной язык; 0x19 — русский.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        if id & 0x3FF == 0x19 { Lang::Ru } else { Lang::En }
    }
    #[cfg(not(windows))]
    {
        let vars = ["LC_ALL", "LC_MESSAGES", "LANG"];
        let russian = vars.iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty());
        if russian.is_some_and(|v| v.starts_with("ru")) { Lang::Ru } else { Lang::En }
    }
}
