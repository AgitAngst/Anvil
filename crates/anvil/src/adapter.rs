//! Тонкие конвертеры между ядром (`anvil_core`) и egui-типами набора.
//!
//! Логики здесь нет: только перевод значений на границах — `Lang`/`ThemeChoice`/
//! `CommonSettings` (настройки и `anvil-update` живут на типах набора) и
//! `Mark`/`Icon`/`Accent` (рисование Пульта — виджеты набора).

/// Язык набора → язык ядра.
pub fn lang_core(lang: anvil_ui::Lang) -> anvil_core::Lang {
    match lang {
        anvil_ui::Lang::Ru => anvil_core::Lang::Ru,
        anvil_ui::Lang::En => anvil_core::Lang::En,
    }
}

/// Язык ядра → язык набора.
pub fn lang_ui(lang: anvil_core::Lang) -> anvil_ui::Lang {
    match lang {
        anvil_core::Lang::Ru => anvil_ui::Lang::Ru,
        anvil_core::Lang::En => anvil_ui::Lang::En,
    }
}

/// Выбор темы ядра → выбор темы набора.
pub fn theme_ui(theme: anvil_core::ThemeChoice) -> anvil_ui::ThemeChoice {
    match theme {
        anvil_core::ThemeChoice::System => anvil_ui::ThemeChoice::System,
        anvil_core::ThemeChoice::Light => anvil_ui::ThemeChoice::Light,
        anvil_core::ThemeChoice::Dark => anvil_ui::ThemeChoice::Dark,
    }
}

/// Общие настройки ядра → настройки набора (для `install`/`auto`/баннера/витрины).
pub fn common_ui(settings: &anvil_core::config::CommonSettings) -> anvil_ui::CommonSettings {
    anvil_ui::CommonSettings {
        theme: theme_ui(settings.theme),
        language: lang_ui(settings.language),
        check_updates: settings.check_updates,
        prerelease: settings.prerelease,
        skip_version: settings.skip_version.clone(),
    }
}

/// Общие настройки набора → настройки ядра (после виджетов набора).
pub fn common_core(settings: anvil_ui::CommonSettings) -> anvil_core::config::CommonSettings {
    anvil_core::config::CommonSettings {
        theme: match settings.theme {
            anvil_ui::ThemeChoice::System => anvil_core::ThemeChoice::System,
            anvil_ui::ThemeChoice::Light => anvil_core::ThemeChoice::Light,
            anvil_ui::ThemeChoice::Dark => anvil_core::ThemeChoice::Dark,
        },
        language: lang_core(settings.language),
        check_updates: settings.check_updates,
        prerelease: settings.prerelease,
        skip_version: settings.skip_version,
    }
}

/// Применить общие настройки ядра к окну egui (тема и язык набора).
pub fn apply_common(ctx: &eframe::egui::Context, settings: &anvil_core::config::CommonSettings) {
    common_ui(settings).apply(ctx);
}

/// Акцент ядра → акцент набора.
pub fn accent_ui(accent: anvil_core::marks::AccentKind) -> anvil_ui::Accent {
    match accent {
        anvil_core::marks::AccentKind::Violet => anvil_ui::Accent::VIOLET,
        anvil_core::marks::AccentKind::Amber => anvil_ui::Accent::AMBER,
        anvil_core::marks::AccentKind::Teal => anvil_ui::Accent::TEAL,
        anvil_core::marks::AccentKind::Rose => anvil_ui::Accent::ROSE,
        anvil_core::marks::AccentKind::Blue => anvil_ui::Accent::BLUE,
        anvil_core::marks::AccentKind::Plum => anvil_ui::Accent::PLUM,
    }
}

/// Значок ядра → значок набора.
pub fn icon_ui(icon: anvil_core::marks::Icon) -> anvil_ui::Icon {
    match icon {
        anvil_core::marks::Icon::ArrowDown => anvil_ui::Icon::ArrowDown,
        anvil_core::marks::Icon::ArrowLeft => anvil_ui::Icon::ArrowLeft,
        anvil_core::marks::Icon::ArrowRight => anvil_ui::Icon::ArrowRight,
        anvil_core::marks::Icon::ArrowUp => anvil_ui::Icon::ArrowUp,
        anvil_core::marks::Icon::Bot => anvil_ui::Icon::Bot,
        anvil_core::marks::Icon::Branch => anvil_ui::Icon::Branch,
        anvil_core::marks::Icon::Broadcast => anvil_ui::Icon::Broadcast,
        anvil_core::marks::Icon::Chat => anvil_ui::Icon::Chat,
        anvil_core::marks::Icon::Check => anvil_ui::Icon::Check,
        anvil_core::marks::Icon::ChevronUp => anvil_ui::Icon::ChevronUp,
        anvil_core::marks::Icon::Clock => anvil_ui::Icon::Clock,
        anvil_core::marks::Icon::Close => anvil_ui::Icon::Close,
        anvil_core::marks::Icon::Code => anvil_ui::Icon::Code,
        anvil_core::marks::Icon::Copy => anvil_ui::Icon::Copy,
        anvil_core::marks::Icon::Cube => anvil_ui::Icon::Cube,
        anvil_core::marks::Icon::Dice => anvil_ui::Icon::Dice,
        anvil_core::marks::Icon::Download => anvil_ui::Icon::Download,
        anvil_core::marks::Icon::Expand => anvil_ui::Icon::Expand,
        anvil_core::marks::Icon::External => anvil_ui::Icon::External,
        anvil_core::marks::Icon::File => anvil_ui::Icon::File,
        anvil_core::marks::Icon::Film => anvil_ui::Icon::Film,
        anvil_core::marks::Icon::Folder => anvil_ui::Icon::Folder,
        anvil_core::marks::Icon::Gamepad => anvil_ui::Icon::Gamepad,
        anvil_core::marks::Icon::Gear => anvil_ui::Icon::Gear,
        anvil_core::marks::Icon::Hammer => anvil_ui::Icon::Hammer,
        anvil_core::marks::Icon::Hive => anvil_ui::Icon::Hive,
        anvil_core::marks::Icon::Image => anvil_ui::Icon::Image,
        anvil_core::marks::Icon::Info => anvil_ui::Icon::Info,
        anvil_core::marks::Icon::Keyboard => anvil_ui::Icon::Keyboard,
        anvil_core::marks::Icon::Layers => anvil_ui::Icon::Layers,
        anvil_core::marks::Icon::Lock => anvil_ui::Icon::Lock,
        anvil_core::marks::Icon::Minus => anvil_ui::Icon::Minus,
        anvil_core::marks::Icon::Moon => anvil_ui::Icon::Moon,
        anvil_core::marks::Icon::More => anvil_ui::Icon::More,
        anvil_core::marks::Icon::Monitor => anvil_ui::Icon::Monitor,
        anvil_core::marks::Icon::Package => anvil_ui::Icon::Package,
        anvil_core::marks::Icon::Pause => anvil_ui::Icon::Pause,
        anvil_core::marks::Icon::Pencil => anvil_ui::Icon::Pencil,
        anvil_core::marks::Icon::Pin => anvil_ui::Icon::Pin,
        anvil_core::marks::Icon::Play => anvil_ui::Icon::Play,
        anvil_core::marks::Icon::Plus => anvil_ui::Icon::Plus,
        anvil_core::marks::Icon::Redo => anvil_ui::Icon::Redo,
        anvil_core::marks::Icon::Refresh => anvil_ui::Icon::Refresh,
        anvil_core::marks::Icon::Rocket => anvil_ui::Icon::Rocket,
        anvil_core::marks::Icon::Save => anvil_ui::Icon::Save,
        anvil_core::marks::Icon::Search => anvil_ui::Icon::Search,
        anvil_core::marks::Icon::Server => anvil_ui::Icon::Server,
        anvil_core::marks::Icon::Speaker => anvil_ui::Icon::Speaker,
        anvil_core::marks::Icon::SpeakerMuted => anvil_ui::Icon::SpeakerMuted,
        anvil_core::marks::Icon::Stop => anvil_ui::Icon::Stop,
        anvil_core::marks::Icon::Sun => anvil_ui::Icon::Sun,
        anvil_core::marks::Icon::Target => anvil_ui::Icon::Target,
        anvil_core::marks::Icon::Terminal => anvil_ui::Icon::Terminal,
        anvil_core::marks::Icon::Tiles => anvil_ui::Icon::Tiles,
        anvil_core::marks::Icon::Trash => anvil_ui::Icon::Trash,
        anvil_core::marks::Icon::Undo => anvil_ui::Icon::Undo,
        anvil_core::marks::Icon::Warning => anvil_ui::Icon::Warning,
        anvil_core::marks::Icon::Window => anvil_ui::Icon::Window,
    }
}

/// Знак ядра → знак набора (для виджетов Пульта и палитры).
pub fn mark_ui(mark: anvil_core::marks::Mark) -> anvil_ui::Mark {
    anvil_ui::Mark { accent: mark.accent.map(accent_ui), icon: icon_ui(mark.icon) }
}
