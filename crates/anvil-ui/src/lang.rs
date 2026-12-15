//! Язык собственных строк набора: кнопки диалогов, окна «О программе» и «Настройки».
//!
//! Строки программы переводит сама программа — тем же [`Dict`] и [`plural`].
//! Набор только знает, какой язык выбран ([`set_language`]), и переводит своё:
//! ключ — русская строка, как у программ на наборе.

use eframe::egui;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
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
}

fn lang_id() -> egui::Id {
    egui::Id::new("anvil-ui-lang")
}

/// Сообщить набору язык программы.
pub fn set_language(ctx: &egui::Context, lang: Lang) {
    ctx.data_mut(|d| d.insert_temp(lang_id(), lang));
}

/// Текущий язык; пока программа не сказала — язык системы.
pub fn language(ctx: &egui::Context) -> Lang {
    ctx.data(|d| d.get_temp(lang_id())).unwrap_or_else(system_language)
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

/// Словарь строк программы: ключ — русская строка, значение — английский перевод.
///
/// Программа объявляет свой словарь рядом с [`Dict::new`], а переводит через
/// [`Dict::tr`] (или [`tr`], если есть `egui::Context`). Ключ, которого нет в
/// словаре, возвращается как есть — как и на русском.
#[derive(Debug, Clone, Copy)]
pub struct Dict(&'static [(&'static str, &'static str)]);

impl Dict {
    /// Словарь из пар «русская строка — английский перевод».
    pub const fn new(entries: &'static [(&'static str, &'static str)]) -> Self {
        Self(entries)
    }

    /// Перевести ключ: на русском — сам ключ, на английском — перевод из словаря.
    pub fn tr<'a>(&self, lang: Lang, key: &'a str) -> &'a str {
        match lang {
            Lang::Ru => key,
            Lang::En => self.english(key).unwrap_or(key),
        }
    }

    /// Английский перевод ключа, если он есть в словаре.
    pub fn english(&self, key: &str) -> Option<&'static str> {
        self.0.iter().find(|(ru, _)| *ru == key).map(|(_, en)| *en)
    }

    /// Пары словаря «ключ — перевод» (для тестов программы).
    pub fn entries(&self) -> &'static [(&'static str, &'static str)] {
        self.0
    }

    /// Что не так со словарём: повтор ключа, пустой перевод, перевод совпадает
    /// с ключом, разное число подстановок `{}` в русской и английской строках.
    /// Пустой список — словарь в порядке; программы проверяют это в своём тесте.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (ru, en) in self.0 {
            if !seen.insert(*ru) {
                problems.push(format!("повтор ключа: {ru}"));
            }
            if en.trim().is_empty() {
                problems.push(format!("пустой перевод: {ru}"));
            } else if ru == en {
                problems.push(format!("перевод совпадает с ключом: {ru}"));
            }
            let slots = |s: &str| s.matches("{}").count();
            if slots(ru) != slots(en) {
                problems.push(format!("разное число подстановок {{}}: {ru}"));
            }
        }
        problems
    }
}

/// Форма множественного числа для числа `n`: русские формы
/// `[один, несколько, много]` («1 профиль», «3 профиля», «11 профилей»),
/// английские `[один, много]` («1 profile», «2 profiles»).
pub fn plural(lang: Lang, n: usize, ru: [&'static str; 3], en: [&'static str; 2]) -> &'static str {
    match lang {
        Lang::Ru => {
            if (11..=14).contains(&(n % 100)) {
                ru[2]
            } else {
                match n % 10 {
                    1 => ru[0],
                    2..=4 => ru[1],
                    _ => ru[2],
                }
            }
        }
        Lang::En => {
            if n == 1 {
                en[0]
            } else {
                en[1]
            }
        }
    }
}

/// Перевести строку набора на текущий язык.
pub fn tr(ctx: &egui::Context, ru: &'static str) -> &'static str {
    DICTIONARY.tr(language(ctx), ru)
}

const DICTIONARY: Dict = Dict::new(&[
    ("Отмена", "Cancel"),
    ("Закрыть", "Close"),
    ("Готово", "Done"),
    ("О программе", "About"),
    ("Настройки", "Settings"),
    ("Версия", "Version"),
    ("Исходный код", "Source code"),
    ("Проверить обновления", "Check for updates"),
    ("Оформление", "Appearance"),
    ("Тема", "Theme"),
    ("Система", "System"),
    ("Светлая", "Light"),
    ("Тёмная", "Dark"),
    ("Язык", "Language"),
    ("Обновления", "Updates"),
    ("Проверять при запуске", "Check on startup"),
    ("Предлагать пред-выпуски", "Offer pre-releases"),
    (
        "Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет.",
        "The app checks GitHub for new versions. Nothing else is sent anywhere.",
    ),
    ("Часть семьи Anvil", "Part of the Anvil family"),
]);

#[cfg(test)]
mod tests {
    use super::*;

    /// Каждая строка, которую набор переводит, есть в словаре.
    #[test]
    fn every_kit_string_has_english() {
        let src = [include_str!("chrome.rs"), include_str!("widgets.rs")].concat();
        let mut missing = Vec::new();
        for (i, _) in src.match_indices("tr(") {
            // Именно вызов tr, а не хвост attr( или str(.
            if src[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
                continue;
            }
            let rest = &src[i + 3..];
            let Some(start) = rest.find('"') else { continue };
            // Только прямые литералы: tr(ctx, "…").
            if rest[..start].contains(')') || rest[..start].len() > 24 {
                continue;
            }
            let body = &rest[start + 1..];
            let end = body.find('"').unwrap();
            let key = &body[..end];
            if DICTIONARY.english(key).is_none() {
                missing.push(key.to_owned());
            }
        }
        assert!(missing.is_empty(), "нет перевода: {missing:?}");
    }

    #[test]
    fn untranslated_falls_back_to_russian() {
        let ctx = egui::Context::default();
        set_language(&ctx, Lang::En);
        assert_eq!(tr(&ctx, "Отмена"), "Cancel");
        assert_eq!(tr(&ctx, "нет такой строки"), "нет такой строки");
        set_language(&ctx, Lang::Ru);
        assert_eq!(tr(&ctx, "Отмена"), "Отмена");
    }

    #[test]
    fn kit_dictionary_is_clean() {
        assert!(DICTIONARY.problems().is_empty(), "{:?}", DICTIONARY.problems());
    }

    #[test]
    fn dict_translates_and_reports_problems() {
        static SAMPLE: Dict = Dict::new(&[
            ("Сохранить", "Save"),
            ("Открыть {}", "Open {}"),
            ("Сохранить", "Store"),
            ("Пусто", ""),
            ("Точка", "Point {}"),
        ]);
        assert_eq!(SAMPLE.tr(Lang::Ru, "Сохранить"), "Сохранить");
        assert_eq!(SAMPLE.tr(Lang::En, "Сохранить"), "Save");
        assert_eq!(SAMPLE.tr(Lang::En, "Открыть {}"), "Open {}");
        assert_eq!(SAMPLE.tr(Lang::En, "нет ключа"), "нет ключа");
        assert_eq!(SAMPLE.entries().len(), 5);
        let problems = SAMPLE.problems();
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().any(|p| p.starts_with("повтор ключа")));
        assert!(problems.iter().any(|p| p.starts_with("пустой перевод")));
        assert!(problems.iter().any(|p| p.starts_with("разное число подстановок")));
    }

    #[test]
    fn plural_follows_russian_and_english_rules() {
        let ru = ["профиль", "профиля", "профилей"];
        let en = ["profile", "profiles"];
        for (n, want) in [
            (0, "профилей"),
            (1, "профиль"),
            (2, "профиля"),
            (4, "профиля"),
            (5, "профилей"),
            (11, "профилей"),
            (12, "профилей"),
            (14, "профилей"),
            (21, "профиль"),
            (22, "профиля"),
            (25, "профилей"),
            (111, "профилей"),
        ] {
            assert_eq!(plural(Lang::Ru, n, ru, en), want, "ru {n}");
        }
        for (n, want) in [(0, "profiles"), (1, "profile"), (2, "profiles"), (21, "profiles")] {
            assert_eq!(plural(Lang::En, n, ru, en), want, "en {n}");
        }
    }
}
