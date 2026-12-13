//! Общий сценарий стенда GPUI/eframe: данные, фильтр, палитры, строки.
//!
//! Здесь нет графики: обе программы обязаны показывать одно и то же, различия —
//! только в фреймворке. Имена и данные выдуманные (публичный репозиторий).

use std::time::Instant;

/// Язык интерфейса.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub fn other(self) -> Self {
        match self {
            Lang::Ru => Lang::En,
            Lang::En => Lang::Ru,
        }
    }
    /// Подпись переключателя на этом языке.
    pub fn label(self) -> &'static str {
        match self {
            Lang::Ru => "RU",
            Lang::En => "EN",
        }
    }
}

/// Тема оформления.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Theme {
    Light,
    Dark,
}

impl Theme {
    pub fn other(self) -> Self {
        match self {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Light,
        }
    }
    pub fn is_dark(self) -> bool {
        matches!(self, Theme::Dark)
    }
}

/// Палитра стенда: подмножество токенов `docs/STYLE.md` (набор 0.8.0) + акцент VIOLET.
/// Цвета — RGB (`0xRRGGBB`); каждый фреймворк переводит сам.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Palette {
    pub bg: u32,
    pub surface: u32,
    pub card: u32,
    pub raised: u32,
    pub hover: u32,
    pub border: u32,
    pub border_strong: u32,
    pub field: u32,
    pub text: u32,
    pub weak: u32,
    pub faint: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_text: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
}

impl Palette {
    pub fn of(theme: Theme) -> Self {
        match theme {
            Theme::Dark => Palette {
                bg: 0x0F0F11,
                surface: 0x161618,
                card: 0x1C1C1F,
                raised: 0x252529,
                hover: 0x2B2B30,
                border: 0x2C2C31,
                border_strong: 0x3D3D44,
                field: 0x121214,
                text: 0xECECEE,
                weak: 0xA0A0A8,
                faint: 0x6E6E76,
                accent: 0xAB7CF6,
                on_accent: 0x150A31,
                accent_text: 0xBF9FFB,
                success: 0x4CC38A,
                warning: 0xE5B54A,
                danger: 0xF2676B,
            },
            Theme::Light => Palette {
                bg: 0xF3F3F4,
                surface: 0xFAFAFA,
                card: 0xFFFFFF,
                raised: 0xF0F0F2,
                hover: 0xE8E8EB,
                border: 0xE2E2E5,
                border_strong: 0xCBCBD0,
                field: 0xFFFFFF,
                text: 0x17171A,
                weak: 0x55555D,
                faint: 0x8A8A92,
                accent: 0x7439D9,
                on_accent: 0xFFFFFF,
                accent_text: 0x6229C4,
                success: 0x16703F,
                warning: 0x8F5F00,
                danger: 0xC4303A,
            },
        }
    }
}

/// Все ключи строк: тест ниже требует перевода RU и EN для каждого.
pub const STRING_KEYS: &[&str] = &[
    "title",
    "search_placeholder",
    "theme",
    "language",
    "dark",
    "light",
    "found",
    "frames",
    "background_event",
    "background_waiting",
    "idle_hint",
    "category_program",
    "category_service",
    "category_project",
    "category_preset",
    "state_ready",
    "state_running",
    "state_update",
    "state_failed",
];

/// Строка интерфейса. Неизвестный ключ возвращает пустую строку (покрытие проверяет тест на `STRING_KEYS`).
pub fn t(lang: Lang, key: &str) -> &'static str {
    let (ru, en) = match key {
        "title" => ("Стенд GPUI и eframe", "GPUI and eframe stand"),
        "search_placeholder" => ("Поиск по выдуманному списку…", "Search the fictional list…"),
        "theme" => ("Тема", "Theme"),
        "language" => ("Язык", "Language"),
        "dark" => ("Тёмная", "Dark"),
        "light" => ("Светлая", "Light"),
        "found" => ("Найдено", "Found"),
        "frames" => ("Кадров", "Frames"),
        "background_event" => ("Фон прислал событие", "Background sent an event"),
        "background_waiting" => ("Фон: ждём событие (~4 с)", "Background: waiting (~4 s)"),
        "idle_hint" => ("Простой: кадров быть не должно", "Idle: no frames should appear"),
        "category_program" => ("Программа", "Program"),
        "category_service" => ("Служба", "Service"),
        "category_project" => ("Проект", "Project"),
        "category_preset" => ("Пресет", "Preset"),
        "state_ready" => ("Готово", "Ready"),
        "state_running" => ("Работает", "Running"),
        "state_update" => ("Есть обновление", "Update available"),
        "state_failed" => ("Упал", "Failed"),
        _ => return "",
    };
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

/// Категория выдуманной записи.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Program,
    Service,
    Project,
    Preset,
}

impl Category {
    pub fn key(self) -> &'static str {
        match self {
            Category::Program => "category_program",
            Category::Service => "category_service",
            Category::Project => "category_project",
            Category::Preset => "category_preset",
        }
    }
    pub fn label(self, lang: Lang) -> &'static str {
        t(lang, self.key())
    }
}

/// Состояние выдуманной записи (смысловые цвета по `Tone` из STYLE.md).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Ready,
    Running,
    Update,
    Failed,
}

impl State {
    pub fn key(self) -> &'static str {
        match self {
            State::Ready => "state_ready",
            State::Running => "state_running",
            State::Update => "state_update",
            State::Failed => "state_failed",
        }
    }
    pub fn label(self, lang: Lang) -> &'static str {
        t(lang, self.key())
    }
    /// Ключ палитры состояния: возвращает цвет из палитры темы.
    pub fn color(self, p: &Palette) -> u32 {
        match self {
            State::Ready => p.success,
            State::Running => p.accent_text,
            State::Update => p.warning,
            State::Failed => p.danger,
        }
    }
}

/// Одна выдуманная запись списка.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Item {
    pub name: String,
    pub category: Category,
    pub version: String,
    pub state: State,
}

/// Сколько записей в демо-списке (прокрутка и виртуализация).
pub const ITEM_COUNT: usize = 1000;

/// Детерминированный список выдуманных записей: одинаковый у обеих программ и от запуска к запуску.
/// Имена — выдуманные сочетания основ, реальных программ владельца нет.
pub fn demo_items() -> Vec<Item> {
    const BASES: &[&str] = &[
        "Альфа",
        "Вектор",
        "Гамма",
        "Дельта",
        "Зенит",
        "Квант",
        "Лира",
        "Меридиан",
        "Нimbus",
        "Орион",
        "Поток",
        "Радар",
        "Сигнал",
        "Тандем",
        "Уран",
        "Фокус",
        "Хронос",
        "Циклон",
        "Эталон",
        "Юнга",
    ];
    const SUFFIXES: &[&str] =
        &["Пилот", "Сервис", "Мастер", "Сканер", "Хранитель", "Пульт", "Мост", "Ядро", "Запись", "Узел"];
    const CATEGORIES: [Category; 4] = [Category::Program, Category::Service, Category::Project, Category::Preset];
    const STATES: [State; 4] = [State::Ready, State::Running, State::Update, State::Failed];

    // Линейный генератор (без зависимостей): состояние — только seed.
    let mut seed: u64 = 0x5EED_2026;
    let mut next = move || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };

    (0..ITEM_COUNT)
        .map(|i| {
            let base = BASES[next() % BASES.len()];
            let suffix = SUFFIXES[next() % SUFFIXES.len()];
            Item {
                // «Nimbus» в списке основ — латиница как есть; остальные основы кириллические.
                name: format!("{base} {suffix} {}", i + 1),
                category: CATEGORIES[next() % CATEGORIES.len()],
                version: format!("{}.{}.*", next() % 5, next() % 20),
                state: STATES[next() % STATES.len()],
            }
        })
        .collect()
}

/// Фильтр по запросу: регистронезависимые подстроки по имени.
pub fn matches(item: &Item, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    q.is_empty() || item.name.to_lowercase().contains(&q)
}

/// Индексы записей, подходящих под запрос (порядок списка сохраняется).
pub fn filter_indices(items: &[Item], query: &str) -> Vec<usize> {
    items.iter().enumerate().filter(|(_, item)| matches(item, query)).map(|(index, _)| index).collect()
}

/// Печать единственной строки первого кадра. Приближение: от входа в `main` (переданный `start`)
/// до первого кадра, без времени создания процесса загрузчиком ОС. См. `docs/GPUI.md`.
pub fn report_first_frame(label: &str, start: Instant, done: &mut bool) {
    if *done {
        return;
    }
    *done = true;
    println!("PILOT_FIRST_FRAME {label} ms={}", start.elapsed().as_millis());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_items_are_deterministic_and_full() {
        let a = demo_items();
        let b = demo_items();
        assert_eq!(a.len(), ITEM_COUNT);
        assert_eq!(a, b);
        assert!(a.iter().all(|item| !item.name.is_empty()));
    }

    #[test]
    fn filter_is_case_insensitive_for_cyrillic() {
        let items = demo_items();
        let upper = filter_indices(&items, "АЛЬФА");
        let lower = filter_indices(&items, "альфа");
        assert_eq!(upper, lower);
        assert!(!upper.is_empty(), "в списке обязаны быть записи «Альфа …»");
        assert!(upper.iter().all(|&i| items[i].name.to_lowercase().contains("альфа")));
        assert_eq!(filter_indices(&items, "").len(), ITEM_COUNT);
        assert!(filter_indices(&items, "неттакойстроки").is_empty());
    }

    #[test]
    fn every_string_key_has_both_languages() {
        for key in STRING_KEYS {
            assert_ne!(t(Lang::Ru, key), "", "нет RU для {key}");
            assert_ne!(t(Lang::En, key), "", "нет EN для {key}");
            assert_ne!(t(Lang::Ru, key), t(Lang::En, key), "RU и EN совпадают для {key}");
        }
    }

    #[test]
    fn palettes_differ_between_themes() {
        let dark = Palette::of(Theme::Dark);
        let light = Palette::of(Theme::Light);
        assert_ne!(dark.bg, light.bg);
        assert_ne!(dark.text, light.text);
        assert_eq!(Theme::Dark.other(), Theme::Light);
        assert_eq!(Lang::Ru.other(), Lang::En);
    }
}
