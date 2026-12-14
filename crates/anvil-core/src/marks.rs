//! Знаки предметов как чистые данные: акцент программы и значок по имени.
//!
//! Рисование остаётся у оболочек: egui — `anvil_ui::icons::paint`, GPUI — свой painter;
//! ядро только называет знак. Имена значков — те же 58, что у набора.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    ArrowDown,
    /// Стрелка назад со стержнем: «назад», «на Пульт».
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    /// Голова робота: бот.
    Bot,
    /// Ветка git.
    Branch,
    /// Точка и расходящиеся волны: служба, сервер как процесс.
    Broadcast,
    /// Облачко реплики: беседа, чат.
    Chat,
    Check,
    /// Галочка вверх — пара к [`Icon::ArrowDown`]: «выше», «свернуть».
    ChevronUp,
    Clock,
    Close,
    /// `</>`: открыть в редакторе.
    Code,
    Copy,
    /// Куб в перспективе: проект Godot (IQube).
    Cube,
    /// Игральный кубик: случайное значение (seed).
    Dice,
    Download,
    /// Четыре угла: вписать, во весь размер.
    Expand,
    /// Рамка со стрелкой из угла: ссылка открывает другое окно, программу или сайт.
    External,
    File,
    /// Кадр плёнки: видео, медиа. Знак FFMincer.
    Film,
    Folder,
    /// Геймпад: игра, проект Unity.
    Gamepad,
    Gear,
    /// Молоток: собрать.
    Hammer,
    /// Соты: ядро и шесть ячеек вокруг. Знак Anvil — центра, на котором держится остальное.
    Hive,
    Image,
    Info,
    /// Клавиатура: сочетания клавиш.
    Keyboard,
    /// Три слоя: стопка, библиотека.
    Layers,
    Lock,
    Minus,
    Moon,
    /// Три точки: ещё действия.
    More,
    /// Монитор: «как в системе».
    Monitor,
    /// Коробка: пакет, зависимость.
    Package,
    Pause,
    Pencil,
    /// Канцелярская кнопка: закрепить.
    Pin,
    Play,
    Plus,
    /// Стрелка вперёд: повторить отменённое.
    Redo,
    Refresh,
    /// Ракета: выпуск.
    Rocket,
    Save,
    Search,
    Server,
    /// Динамик с волнами: звук, громкость. Волны по уровню — [`speaker`].
    Speaker,
    /// Динамик с крестом вместо волн: без звука.
    SpeakerMuted,
    Stop,
    Sun,
    /// Мишень: полигон, стенд.
    Target,
    Terminal,
    /// Четыре плитки: каналы, сетка. Знак Tetrachrome.
    Tiles,
    Trash,
    /// Стрелка назад: отменить.
    Undo,
    Warning,
    /// Окно с заголовком: «к окну».
    Window,
}

impl Icon {
    /// Все значки — для выбора в программах и витрины.
    pub const ALL: [Icon; 58] = [
        Icon::ArrowDown,
        Icon::ArrowLeft,
        Icon::ArrowRight,
        Icon::ArrowUp,
        Icon::Bot,
        Icon::Branch,
        Icon::Broadcast,
        Icon::Chat,
        Icon::Check,
        Icon::ChevronUp,
        Icon::Clock,
        Icon::Close,
        Icon::Code,
        Icon::Copy,
        Icon::Cube,
        Icon::Dice,
        Icon::Download,
        Icon::Expand,
        Icon::External,
        Icon::File,
        Icon::Film,
        Icon::Folder,
        Icon::Gamepad,
        Icon::Gear,
        Icon::Hammer,
        Icon::Hive,
        Icon::Image,
        Icon::Info,
        Icon::Keyboard,
        Icon::Layers,
        Icon::Lock,
        Icon::Minus,
        Icon::Moon,
        Icon::More,
        Icon::Monitor,
        Icon::Package,
        Icon::Pause,
        Icon::Pencil,
        Icon::Pin,
        Icon::Play,
        Icon::Plus,
        Icon::Redo,
        Icon::Refresh,
        Icon::Rocket,
        Icon::Save,
        Icon::Search,
        Icon::Server,
        Icon::Speaker,
        Icon::SpeakerMuted,
        Icon::Stop,
        Icon::Sun,
        Icon::Target,
        Icon::Terminal,
        Icon::Tiles,
        Icon::Trash,
        Icon::Undo,
        Icon::Warning,
        Icon::Window,
    ];

    /// Значок по имени из настроек (`icon = "target"`); регистр не важен.
    pub fn named(name: &str) -> Option<Icon> {
        Some(match name.to_lowercase().as_str() {
            "cube" => Icon::Cube,
            "gamepad" => Icon::Gamepad,
            "target" => Icon::Target,
            "layers" => Icon::Layers,
            "tiles" => Icon::Tiles,
            "film" => Icon::Film,
            "image" => Icon::Image,
            "rocket" => Icon::Rocket,
            _ => return None,
        })
    }
}

/// Фирменный цвет программы семьи — без палитры: какой акцент, решают оболочки
/// (имена совпадают с `anvil_ui::Accent::name`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentKind {
    Violet,
    Amber,
    Teal,
    Rose,
    Blue,
    Plum,
}

impl AccentKind {
    pub fn name(self) -> &'static str {
        match self {
            AccentKind::Violet => "Violet",
            AccentKind::Amber => "Amber",
            AccentKind::Teal => "Teal",
            AccentKind::Rose => "Rose",
            AccentKind::Blue => "Blue",
            AccentKind::Plum => "Plum",
        }
    }
}

/// Знак предмета: акцент программы (`None` — нейтральный знак) и значок.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub accent: Option<AccentKind>,
    pub icon: Icon,
}

pub mod family {
    use super::{AccentKind, Icon, Mark};

    /// Бинарники семьи и их знаки.
    pub const MARKS: &[(&str, Mark)] = &[
        ("anvil", Mark { accent: Some(AccentKind::Violet), icon: Icon::Hive }),
        ("amber-desktop", Mark { accent: Some(AccentKind::Amber), icon: Icon::Chat }),
        ("amber-admin", Mark { accent: Some(AccentKind::Amber), icon: Icon::Server }),
        ("amber-server", Mark { accent: Some(AccentKind::Amber), icon: Icon::Broadcast }),
        ("amber-bot", Mark { accent: Some(AccentKind::Amber), icon: Icon::Bot }),
        ("tetrachrome", Mark { accent: Some(AccentKind::Teal), icon: Icon::Tiles }),
        ("ffmincer", Mark { accent: Some(AccentKind::Rose), icon: Icon::Film }),
    ];

    /// Знак бинарника семьи по имени (без `.exe`, без учёта регистра).
    pub fn mark_of(binary: &str) -> Option<Mark> {
        let name = binary.strip_suffix(".exe").unwrap_or(binary);
        MARKS.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, m)| *m)
    }

    /// Нейтральный знак — для всего, что не программа на `anvil-ui`: проекты Godot и Unity.
    pub const fn neutral(icon: Icon) -> Mark {
        Mark { accent: None, icon }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_binaries_have_their_marks() {
        assert_eq!(family::mark_of("amber-desktop.exe").map(|m| m.icon), Some(Icon::Chat));
        assert_eq!(family::mark_of("Anvil").map(|m| m.accent), Some(Some(AccentKind::Violet)));
        assert!(family::mark_of("uniffi-bindgen").is_none());
        assert_eq!(Icon::ALL.len(), 58);
    }
}
