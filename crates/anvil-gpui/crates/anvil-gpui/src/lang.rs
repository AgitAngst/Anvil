//! Язык интерфейса набора: словарь RU/EN собственных строк набора.
//!
//! Основной путь — язык аргументом в [`tr`]: состояние вида программы его держит
//! и переключает на ходу. Для программ-мигрантов с egui-набора есть глобалы
//! [`set_language`]/[`language`]/[`tr_ctx`] с сигнатурами как там (`ctx` — `&App`):
//! обе стороны живут на одних настройках приложения
//! ([`KitSettings::language`](crate::bootstrap::KitSettings)), своего второго
//! хранилища язык не заводит.
//! Ключ перевода — русская строка; строки программы переводит сама программа.
//! Словарь повторяет пары `crates/anvil-ui/src/lang.rs` (строки `chrome.rs` и `widgets.rs`
//! набора) и фразы витрины. Самоназвания в выборе языка берутся из [`Lang::native_name`],
//! а не из словаря: там «Русский» и «English» на обоих языках.

/// Язык интерфейса. Значение маленькое и копируемое: его держит состояние вида программы.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "lowercase"))]
pub enum Lang {
    Ru,
    #[default]
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Ru, Lang::En];

    /// Название языка на нём самом — так его узнают, даже не понимая текущего.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
        }
    }

    /// Язык по локали (`ru`, `ru-RU`, `ru_RU.UTF-8`, `en_US.UTF-8@euro` — регистр не важен).
    /// Решению идёт только первичный подтег; неподдерживаемый язык и пустая строка — `None`,
    /// запасной вариант выбирает вызывающий (в [`system_language`] это английский).
    pub fn from_locale(locale: &str) -> Option<Lang> {
        let primary = locale.trim().split(['.', '@']).next()?.split(['-', '_']).next()?;
        match primary.to_ascii_lowercase().as_str() {
            "ru" => Some(Lang::Ru),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

/// Язык интерфейса системы при старте: русский, если система по-русски, иначе английский.
/// Только читает систему (LANGID на Windows, `LC_ALL`/`LC_MESSAGES`/`LANG` иначе), ничего не меняет.
pub fn system_language() -> Lang {
    #[cfg(windows)]
    {
        // Младшие 10 бит LANGID — основной язык; 0x19 — русский.
        let id = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() };
        from_langid(u32::from(id))
    }
    #[cfg(not(windows))]
    {
        let values: Vec<String> =
            ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|var| std::env::var(var).ok()).collect();
        resolve_locales(values.iter().map(String::as_str))
    }
}

/// Язык по LANGID: первичный язык — младшие 10 бит, русский — 0x19, всё остальное — английский.
#[allow(dead_code)] // на не-Windows не вызывается: систему там читают из переменных окружения
fn from_langid(id: u32) -> Lang {
    if id & 0x3FF == 0x19 { Lang::Ru } else { Lang::En }
}

/// Первая непустая локаль решает (как в `anvil-ui`); неподдерживаемая или пустой список — английский.
#[allow(dead_code)] // на Windows не вызывается: там систему читают по LANGID
fn resolve_locales<'a>(locales: impl IntoIterator<Item = &'a str>) -> Lang {
    for locale in locales {
        if !locale.trim().is_empty() {
            return Lang::from_locale(locale).unwrap_or_default();
        }
    }
    Lang::default()
}

/// Сообщить набору язык программы — аналог `set_language(ctx, ..)` в `anvil-ui`:
/// пишется в настройки приложения, откуда его читают и [`language`], и рендеры
/// через [`KitSettings::of`](crate::bootstrap::KitSettings::of).
pub fn set_language(cx: &mut gpui::App, lang: Lang) {
    crate::bootstrap::KitSettings::update(cx, |settings| settings.language = lang);
}

/// Текущий язык программы — аналог `language(ctx)` в `anvil-ui`: из настроек
/// приложения; настройки не поставлены — язык системы ([`system_language`]),
/// как значение по умолчанию `KitSettings`.
pub fn language(cx: &gpui::App) -> Lang {
    crate::bootstrap::KitSettings::of(cx).language
}

/// Перевести строку набора на текущий язык приложения — аналог `tr(ctx, ..)`
/// в `anvil-ui`: [`language`] и [`tr`] одним вызовом.
pub fn tr_ctx(cx: &gpui::App, ru: &'static str) -> &'static str {
    tr(language(cx), ru)
}

/// Перевести строку набора на язык `lang`. Нет перевода — остаётся русская строка (ключ).
pub fn tr(lang: Lang, key: &'static str) -> &'static str {
    match lang {
        Lang::Ru => key,
        Lang::En => english(key).unwrap_or(key),
    }
}

fn english(ru: &str) -> Option<&'static str> {
    DICTIONARY.iter().find(|(key, _)| *key == ru).map(|(_, en)| *en)
}

/// Пары «русский ключ — английский перевод». Порядок — как в словаре `anvil-ui`, витринные
/// фразы добавлены в конце; тест полноты и дублей ниже следит за этим списком.
const DICTIONARY: &[(&str, &str)] = &[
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
    ("Акцент", "Accent"),
    ("Обновления", "Updates"),
    ("Проверять при запуске", "Check on startup"),
    ("Предлагать пред-выпуски", "Offer pre-releases"),
    (
        "Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет.",
        "The app checks GitHub for new versions. Nothing else is sent anywhere.",
    ),
    ("Часть семьи Anvil", "Part of the Anvil family"),
    ("Русский", "Russian"),
    ("Английский", "English"),
    ("Кнопка", "Button"),
    ("Пример", "Example"),
    // Реальные ключи минимального окна-примера (`crates/window-example`).
    ("Пример окна", "Window example"),
    ("Сейчас", "Now"),
    ("Основа набора: тема и язык переключаются на ходу", "Kit foundation: theme and language switch on the fly"),
    // Ключи примера кнопок (`examples/buttons.rs`).
    ("Кнопки", "Buttons"),
    ("Сохранить", "Save"),
    ("Подробнее", "More"),
    ("Удалить", "Delete"),
    ("Недоступна", "Unavailable"),
    ("Нажмите любую кнопку — здесь появится результат", "Press any button — the result appears here"),
    ("Последняя активация", "Last activation"),
    ("нажатий", "presses"),
    ("Всего нажатий", "Total presses"),
    ("Каждое нажатие — плюс один к счётчику своей кнопки", "Each press adds one to its button counter"),
    (
        "Tab ходит по теме, языку и кнопкам; Enter и Space нажимают сфокусированную кнопку; отключённая не получает фокус",
        "Tab moves through theme, language and buttons; Enter and Space press the focused button; a disabled one never takes focus",
    ),
    // Ключи примера значков (`examples/icons.rs`).
    ("Значки набора — 58", "Kit icons — 58"),
    ("anvil-gpui — значки", "anvil-gpui — icons"),
    ("Динамик (speaker), уровень:", "Speaker (speaker), level:"),
    ("speaker, уровень", "speaker, level"),
    ("speaker, без звука", "speaker, muted"),
    ("без звука", "muted"),
    (
        "Все 58 значков видны при минимальном окне 1040×640: тема и язык переключаются на ходу",
        "All 58 icons fit the minimum 1040×640 window: theme and language switch on the fly",
    ),
    // Ключи страницы-индикаторов (`examples/indicators.rs`). «Сохранить» выше — общий ключ обеих страниц.
    ("Индикаторы", "Indicators"),
    ("Ход работы", "Progress"),
    ("Загрузка", "Loading"),
    ("Сборка", "Build"),
    ("Работа", "Working"),
    ("Доля", "Fraction"),
    ("Остановить анимации", "Stop animations"),
    ("Включить анимации", "Start animations"),
    ("Клавиши", "Keys"),
    ("Переключатель", "Switch"),
    // Ключи кнопок-значков в примере (`examples/buttons.rs`).
    ("Обновить", "Refresh"),
    ("Поиск", "Search"),
    ("Кнопки-значки", "Icon buttons"),
    // Ключи примера навигации (`examples/navigation.rs`). «Работа» выше уже
    // занято индикаторами (Working) — вкладка зовётся «Задачи», дублей в
    // словаре быть не должно (тест на дубли это ловит).
    ("Навигация", "Navigation"),
    ("Обзор", "Overview"),
    ("Задачи", "Tasks"),
    ("Ресурсы", "Resources"),
    ("Вкладка", "Tab"),
    ("Журнал", "Journal"),
    ("Во всю ширину", "Full width"),
    (
        "Автоматически определять тему оформления по текущей системе",
        "Automatically detect the appearance theme from the current system",
    ),
    (
        "Всегда показывать светлое оформление всего интерфейса программы",
        "Always show the light appearance of the whole program interface",
    ),
    (
        "Всегда показывать тёмное оформление всего интерфейса программы",
        "Always show the dark appearance of the whole program interface",
    ),
    // Ключи страницы обратной связи (`examples/feedback.rs`): текст и тосты.
    ("Текст набора", "Kit text"),
    ("Текст набора: заголовки, пояснения, бейджи и точки", "Kit text: headings, notes, badges and dots"),
    (
        "Карточка целиком: поля 16, заголовок со значком, пояснение под ним.",
        "The whole card: 16 padding, a titled header with an icon, a note below it.",
    ),
    ("Выпустить Lantern?", "Release Lantern?"),
    ("Заголовки", "Headings"),
    ("Текст", "Text"),
    (
        "Пояснение к сборке: если компилятор сообщает, что не хватает места на диске E:, остановите сборку и освободите место — артефакты набор сам не удаляет, чужие файлы не трогает.",
        "Build note: if the compiler reports that disk E: is out of space, stop the build and free some space — the kit never deletes artifacts on its own and never touches foreign files.",
    ),
    ("Что произойдёт при выпуске", "What happens on release"),
    (
        "Сначала собираются все пакеты рабочей области, затем прогоняются тесты и линтер, и только после этого создаётся тег версии; если что-то упадёт, окно останется открытым и покажет ошибку целиком.",
        "First every workspace package is built, then tests and the linter run, and only then is the version tag created; if anything fails, the window stays open and shows the whole error.",
    ),
    ("Путь к файлу", "File path"),
    ("Состояние", "State"),
    ("+4 коммита", "+4 commits"),
    ("CI пройден", "CI passed"),
    ("Есть правки", "Has changes"),
    ("CI упал", "CI failed"),
    ("Запущено", "Running"),
    ("Состояние прочитано", "State read"),
    ("Оповещения", "Toasts"),
    ("Обычный тост", "Plain toast"),
    ("Тост ошибки", "Error toast"),
    ("Постоянный тост", "Sticky toast"),
    ("Несколько подряд", "Several in a row"),
    ("Длинный тост", "Long toast"),
    ("Закрыть постоянное", "Dismiss sticky"),
    ("Проект собран", "Project built"),
    ("Сборка упала", "Build failed"),
    ("Держится до закрытия", "Stays until dismissed"),
    ("Первый тост", "First toast"),
    ("Второй тост", "Second toast"),
    ("Третий тост", "Third toast"),
    (
        "Длинное уведомление о завершении сборки: собрано 214 файлов из 301, тесты ещё идут, окно можно свернуть — уведомление останется здесь до конца своей жизни.",
        "A long build-completion notice: 214 of 301 files built, tests still running, the window can be minimized — the notice stays here until its life ends.",
    ),
    // Ключи примера ввода (`examples/input.rs`).
    ("Ввод", "Text input"),
    ("Название проекта", "Project name"),
    ("Введите название", "Type a name"),
    ("Поиск проектов", "Search projects"),
    ("Найти проект…", "Find a project…"),
    ("Очистить поиск", "Clear search"),
    ("Поле недоступно", "Field unavailable"),
    ("Подходит проектов", "Matching projects"),
    ("Ничего не найдено", "Nothing found"),
    ("Всего изменений", "Total changes"),
    ("Отправок", "Submits"),
    ("Кадры", "Frames"),
    (
        "Ctrl+K — фокус в поиск; Enter — отправить; Esc в поиске — очистить",
        "Ctrl+K focuses search; Enter submits; Esc in search clears",
    ),
    // Ключи примера меню (`examples/menus.rs`).
    ("Меню", "Menus"),
    ("Действия", "Actions"),
    ("Демо оформления…", "Appearance demo…"),
    ("Открыть anvil.toml", "Open anvil.toml"),
    ("Выпуск (нужен CI)", "Release (CI required)"),
    ("Профили", "Profiles"),
    ("Длинное меню", "Long menu"),
    ("Открыть длинное меню", "Open the long menu"),
    ("Открыто", "Open"),
    ("Закрыто", "Closed"),
    ("Уход", "Closing"),
    (
        "Обычное меню у правого верхнего угла; длинное — у правого нижнего: внизу не помещается и открывается вверх, стрелки прокручивают список к сфокусированному пункту",
        "A plain menu at the top-right corner; the long one at the bottom-right: it does not fit below and opens upward, arrows scroll the list to the focused item",
    ),
    // Ключи сцены раздельной кнопки в примере меню.
    ("Запустить", "Run"),
    ("Другие профили…", "Other profiles…"),
    ("Запустить (недоступна)", "Run (unavailable)"),
    ("Другие профили (недоступно)", "Other profiles (unavailable)"),
    ("Раздельная кнопка", "Split button"),
    // Ключи сцены выбора в примере меню.
    ("Профиль", "Profile"),
    ("Пустой список", "Empty list"),
    // Ключи страницы диалогов (`examples/dialogs.rs`).
    ("Диалоги", "Dialogs"),
    ("Настройки…", "Settings…"),
    ("Открыть настройки", "Open settings"),
    ("Удалить проект…", "Delete project…"),
    ("Открыть подтверждение", "Open confirmation"),
    ("Обновить всё", "Refresh all"),
    ("Фоновое действие", "Background action"),
    ("Тёмная тема", "Dark theme"),
    ("Оформление применяется сразу, без кнопки «Сохранить».", "Appearance applies immediately, with no Save button."),
    ("Диалог: окно поверх затемнения", "Dialog: a window over a dimmed backdrop"),
    ("Проект будет удалён без корзины", "The project will be deleted without a trash"),
    ("Исходный код на диске останется", "The source code on disk will stay"),
    ("Удаление выполняется…", "Deleting…"),
    ("Проект удалён", "Project deleted"),
    ("Удаление отменено", "Delete cancelled"),
    ("Удалить проект?", "Delete the project?"),
    ("Настройки закрыты", "Settings closed"),
    ("Диалог закрыт", "Dialog closed"),
    ("Переименовать…", "Rename…"),
    ("Открыть переименование", "Open rename"),
    ("Переименовать проект?", "Rename the project?"),
    // Ключи примера движения (`examples/motion_effects.rs`).
    ("Движение", "Motion"),
    ("Скелетон", "Skeleton"),
    ("Живая точка", "Live dot"),
    ("Связь есть", "Connected"),
    ("Печатает…", "Typing…"),
    ("Результат", "Result"),
    ("Сыграть снова", "Play again"),
    ("Ошибка", "Error"),
    ("Встряска", "Shake"),
    ("Встряхнуть", "Shake it"),
    ("Неверный ввод", "Invalid input"),
    ("Появление", "Enter"),
    ("Строка списка", "List row"),
    ("Изменилось", "Changed"),
    ("Сменить значение", "Change value"),
    ("Раскрытие", "Reveal"),
    ("Показать детали", "Show details"),
    ("Скрыть детали", "Hide details"),
    ("Детали показа", "Reveal details"),
    // Ключи примера тем (`examples/themes.rs`).
    ("Темы", "Themes"),
    ("Контраст", "Contrast"),
    ("Обычный", "Normal"),
    ("Высокий контраст", "High contrast"),
    ("Контраст светлый", "High-contrast light"),
    ("Контраст тёмный", "High-contrast dark"),
    ("Фиолетовый", "Violet"),
    ("Янтарный", "Amber"),
    ("Бирюзовый", "Teal"),
    ("Розовый", "Rose"),
    ("Синий", "Blue"),
    ("Сливовый", "Plum"),
    ("Пурпурный", "Magenta"),
    ("Палитра", "Palette"),
    ("Меньше движения", "Reduce motion"),
    ("Подмена палитры", "Palette override"),
    ("Поставить подмену: тёмная контрастная", "Set override: dark high-contrast"),
    ("Снять подмену палитры", "Clear palette override"),
    ("Исполнение", "Scheme"),
    // Ключи страницы чипов и полей (`examples/chips.rs`).
    ("Чипы и поля", "Chips and fields"),
    ("Знаки предметов", "Item marks"),
    ("установлена", "installed"),
    ("сборка", "build"),
    ("не установлена", "not installed"),
    ("Ветка", "Branch"),
    ("Готов, когда", "Ready when"),
    ("запустить", "run"),
    ("из кода", "from code"),
    ("Изменить…", "Change…"),
    ("Свободно", "Free"),
    ("Занято", "Busy"),
    ("2 из 4 работают", "2 of 4 running"),
    ("Цепочка", "Chain"),
    ("Поле сочетания", "Hotkey field"),
    // Ключи примера ползунков и контейнеров (`examples/slider.rs`).
    ("Ползунки и контейнеры", "Sliders and containers"),
    ("Ползунки", "Sliders"),
    ("Контейнеры", "Containers"),
    ("Громкость", "Volume"),
    ("Баланс", "Balance"),
    ("Центр", "Center"),
    ("Уровень сигнала", "Signal level"),
    ("Приглушённый ползунок", "Dimmed slider"),
    ("Недоступный ползунок", "Disabled slider"),
    ("Позже", "Later"),
    ("Доступно обновление", "Update available"),
    ("Вышла новая версия", "A new version is out"),
    ("Заметок пока нет", "No notes yet"),
    ("Здесь появятся новые заметки", "New notes will appear here"),
    ("Карточка", "Card"),
    (
        "Стрелки, PageUp/PageDown, Home/End и колесо двигают ползунок в фокусе",
        "Arrows, PageUp/PageDown, Home/End and the wheel move the focused slider",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Строки набора из `anvil-ui` и фразы витрины, которые словарь обязан покрывать.
    const REQUIRED: &[&str] = &[
        "Отмена",
        "Закрыть",
        "Готово",
        "О программе",
        "Настройки",
        "Версия",
        "Исходный код",
        "Проверить обновления",
        "Оформление",
        "Тема",
        "Система",
        "Светлая",
        "Тёмная",
        "Язык",
        "Акцент",
        "Обновления",
        "Проверять при запуске",
        "Предлагать пред-выпуски",
        "Программа сама узнаёт о новых версиях на GitHub. Больше ничего наружу не отправляет.",
        "Часть семьи Anvil",
        "Русский",
        "Английский",
        "Кнопка",
        "Пример",
        "Пример окна",
        "Сейчас",
        "Основа набора: тема и язык переключаются на ходу",
        "Кнопки",
        "Сохранить",
        "Подробнее",
        "Удалить",
        "Недоступна",
        "Нажмите любую кнопку — здесь появится результат",
        "Последняя активация",
        "нажатий",
        "Всего нажатий",
        "Каждое нажатие — плюс один к счётчику своей кнопки",
        "Tab ходит по теме, языку и кнопкам; Enter и Space нажимают сфокусированную кнопку; отключённая не получает фокус",
        "Значки набора — 58",
        "anvil-gpui — значки",
        "Динамик (speaker), уровень:",
        "speaker, уровень",
        "speaker, без звука",
        "без звука",
        "Все 58 значков видны при минимальном окне 1040×640: тема и язык переключаются на ходу",
        "Индикаторы",
        "Ход работы",
        "Загрузка",
        "Сборка",
        "Работа",
        "Доля",
        "Остановить анимации",
        "Включить анимации",
        "Клавиши",
        "Переключатель",
        "Обновить",
        "Поиск",
        "Кнопки-значки",
        "Навигация",
        "Обзор",
        "Задачи",
        "Ресурсы",
        "Вкладка",
        "Журнал",
        "Во всю ширину",
        "Автоматически определять тему оформления по текущей системе",
        "Всегда показывать светлое оформление всего интерфейса программы",
        "Всегда показывать тёмное оформление всего интерфейса программы",
        "Текст набора",
        "Текст набора: заголовки, пояснения, бейджи и точки",
        "Карточка целиком: поля 16, заголовок со значком, пояснение под ним.",
        "Выпустить Lantern?",
        "Заголовки",
        "Текст",
        "Пояснение к сборке: если компилятор сообщает, что не хватает места на диске E:, остановите сборку и освободите место — артефакты набор сам не удаляет, чужие файлы не трогает.",
        "Что произойдёт при выпуске",
        "Сначала собираются все пакеты рабочей области, затем прогоняются тесты и линтер, и только после этого создаётся тег версии; если что-то упадёт, окно останется открытым и покажет ошибку целиком.",
        "Путь к файлу",
        "Состояние",
        "+4 коммита",
        "CI пройден",
        "Есть правки",
        "CI упал",
        "Запущено",
        "Состояние прочитано",
        "Оповещения",
        "Обычный тост",
        "Тост ошибки",
        "Постоянный тост",
        "Несколько подряд",
        "Длинный тост",
        "Закрыть постоянное",
        "Проект собран",
        "Сборка упала",
        "Держится до закрытия",
        "Первый тост",
        "Второй тост",
        "Третий тост",
        "Длинное уведомление о завершении сборки: собрано 214 файлов из 301, тесты ещё идут, окно можно свернуть — уведомление останется здесь до конца своей жизни.",
        // Ключи примера движения (`examples/motion_effects.rs`).
        "Движение",
        "Скелетон",
        "Живая точка",
        "Связь есть",
        "Печатает…",
        "Результат",
        "Сыграть снова",
        "Ошибка",
        "Встряска",
        "Встряхнуть",
        "Неверный ввод",
        "Появление",
        "Строка списка",
        "Изменилось",
        "Сменить значение",
        "Раскрытие",
        "Показать детали",
        "Скрыть детали",
        "Детали показа",
        // Ключи примера ввода (`examples/input.rs`).
        "Ввод",
        "Название проекта",
        "Введите название",
        "Поиск проектов",
        "Найти проект…",
        "Очистить поиск",
        "Поле недоступно",
        "Подходит проектов",
        "Ничего не найдено",
        "Всего изменений",
        "Отправок",
        "Кадры",
        "Ctrl+K — фокус в поиск; Enter — отправить; Esc в поиске — очистить",
        // Ключи примера меню (`examples/menus.rs`).
        "Меню",
        "Действия",
        "Демо оформления…",
        "Открыть anvil.toml",
        "Выпуск (нужен CI)",
        "Профили",
        "Длинное меню",
        "Открыть длинное меню",
        "Открыто",
        "Закрыто",
        "Уход",
        "Обычное меню у правого верхнего угла; длинное — у правого нижнего: внизу не помещается и открывается вверх, стрелки прокручивают список к сфокусированному пункту",
        // Ключи сцены раздельной кнопки в примере меню.
        "Запустить",
        "Другие профили…",
        "Запустить (недоступна)",
        "Другие профили (недоступно)",
        "Раздельная кнопка",
        // Ключи сцены выбора в примере меню.
        "Профиль",
        "Пустой список",
        "Диалоги",
        "Настройки…",
        "Открыть настройки",
        "Удалить проект…",
        "Открыть подтверждение",
        "Обновить всё",
        "Фоновое действие",
        "Тёмная тема",
        "Оформление применяется сразу, без кнопки «Сохранить».",
        "Диалог: окно поверх затемнения",
        "Проект будет удалён без корзины",
        "Исходный код на диске останется",
        "Удаление выполняется…",
        "Проект удалён",
        "Удаление отменено",
        "Удалить проект?",
        "Настройки закрыты",
        "Диалог закрыт",
        "Переименовать…",
        "Открыть переименование",
        "Переименовать проект?",
        // Ключи примера тем (`examples/themes.rs`).
        "Темы",
        "Контраст",
        "Обычный",
        "Высокий контраст",
        "Контраст светлый",
        "Контраст тёмный",
        "Фиолетовый",
        "Янтарный",
        "Бирюзовый",
        "Розовый",
        "Синий",
        "Сливовый",
        "Пурпурный",
        "Палитра",
        "Меньше движения",
        "Подмена палитры",
        "Поставить подмену: тёмная контрастная",
        "Снять подмену палитры",
        "Исполнение",
        // Ключи страницы чипов и полей (`examples/chips.rs`).
        "Чипы и поля",
        "Знаки предметов",
        "установлена",
        "сборка",
        "не установлена",
        "Ветка",
        "Готов, когда",
        "запустить",
        "из кода",
        "Изменить…",
        "Свободно",
        "Занято",
        "2 из 4 работают",
        "Цепочка",
        "Поле сочетания",
        // Ключи примера ползунков и контейнеров (`examples/slider.rs`).
        "Ползунки и контейнеры",
        "Ползунки",
        "Контейнеры",
        "Громкость",
        "Баланс",
        "Центр",
        "Уровень сигнала",
        "Приглушённый ползунок",
        "Недоступный ползунок",
        "Позже",
        "Доступно обновление",
        "Вышла новая версия",
        "Заметок пока нет",
        "Здесь появятся новые заметки",
        "Карточка",
        "Стрелки, PageUp/PageDown, Home/End и колесо двигают ползунок в фокусе",
    ];

    #[test]
    fn dictionary_covers_kit_and_gallery_phrases() {
        let missing: Vec<_> = REQUIRED.iter().filter(|key| english(key).is_none()).collect();
        assert!(missing.is_empty(), "нет перевода: {missing:?}");
        for key in REQUIRED {
            assert_eq!(tr(Lang::Ru, key), *key, "русский — сам ключ: {key:?}");
            let en = tr(Lang::En, key);
            assert!(!en.is_empty() && en != *key, "пустой или непереведённый английский: {key:?} -> {en:?}");
        }
    }

    #[test]
    fn dictionary_has_no_duplicates_or_gaps() {
        let mut seen = BTreeSet::new();
        for (key, en) in DICTIONARY {
            assert!(!key.is_empty() && !en.is_empty(), "пустая пара: {key:?} -> {en:?}");
            assert!(seen.insert(*key), "дубль ключа в словаре: {key:?}");
        }
        let extra: Vec<_> = seen.iter().filter(|key| !REQUIRED.contains(key)).collect();
        assert!(extra.is_empty(), "в словаре есть лишнее против REQUIRED: {extra:?}");
    }

    #[test]
    fn tr_translates_and_falls_back_to_key() {
        assert_eq!(tr(Lang::En, "Отмена"), "Cancel");
        assert_eq!(tr(Lang::Ru, "Отмена"), "Отмена");
        assert_eq!(tr(Lang::En, "нет такой строки"), "нет такой строки");
        assert_eq!(tr(Lang::Ru, "нет такой строки"), "нет такой строки");
    }

    /// Ключи, которые на самом деле зовёт минимальное окно (`window-example`):
    /// без перевода пример молча показал бы русский ключ на английском языке.
    #[test]
    fn window_example_keys_are_covered() {
        for key in [
            "Пример окна",
            "Тема",
            "Светлая",
            "Тёмная",
            "Язык",
            "Сейчас",
            "Основа набора: тема и язык переключаются на ходу",
        ] {
            let en = tr(Lang::En, key);
            assert!(en != key && !en.is_empty(), "нет перевода для окна-примера: {key:?} -> {en:?}");
            assert_eq!(tr(Lang::Ru, key), key);
        }
        assert_eq!(tr(Lang::En, "Пример окна"), "Window example");
        assert_eq!(tr(Lang::En, "Сейчас"), "Now");
    }

    #[test]
    fn locale_parsing_reads_primary_subtag() {
        for locale in ["ru", "RU", "ru-RU", "ru_RU", "ru_RU.UTF-8", " ru-RU.UTF-8@euro ", "RU_ru"] {
            assert_eq!(Lang::from_locale(locale), Some(Lang::Ru), "локаль: {locale:?}");
        }
        for locale in ["en", "EN", "en-US", "en_US.UTF-8", "en-GB@euro"] {
            assert_eq!(Lang::from_locale(locale), Some(Lang::En), "локаль: {locale:?}");
        }
        for locale in ["", " ", ".UTF-8", "C", "POSIX", "de-DE", "fr_FR.UTF-8", "russian"] {
            assert_eq!(Lang::from_locale(locale), None, "локаль: {locale:?}");
        }
    }

    #[test]
    fn locale_resolution_falls_back_to_english() {
        assert_eq!(resolve_locales([] as [&str; 0]), Lang::En);
        assert_eq!(resolve_locales(["", "  "]), Lang::En);
        assert_eq!(resolve_locales(["de_DE.UTF-8"]), Lang::En);
        assert_eq!(resolve_locales(["", "ru_RU.UTF-8"]), Lang::Ru);
        assert_eq!(resolve_locales(["en_US.UTF-8", "ru_RU.UTF-8"]), Lang::En, "первая непустая решает");
        assert_eq!(resolve_locales(["C", "ru_RU.UTF-8"]), Lang::En, "неподдерживаемая первая — запасной английский");
    }

    #[test]
    fn langid_parsing_reads_primary_language() {
        assert_eq!(from_langid(0x0419), Lang::Ru, "ru-RU");
        assert_eq!(from_langid(0x0019), Lang::Ru, "только первичный язык");
        assert_eq!(from_langid(0x0409), Lang::En, "en-US");
        assert_eq!(from_langid(0x0809), Lang::En, "en-GB");
        assert_eq!(from_langid(0x0407), Lang::En, "de-DE — запасной английский");
        assert_eq!(from_langid(0), Lang::En);
    }

    /// Только чтение системы: тесты не меняют окружение и настройки ПК, результат — любой из двух.
    #[test]
    fn system_language_is_supported() {
        assert!(matches!(system_language(), Lang::Ru | Lang::En));
    }

    /// Глобалы для программ-мигрантов с egui живёт на настройках приложения:
    /// `set_language` пишет туда же, откуда читает `KitSettings::of`.
    #[gpui::test]
    fn language_globals_follow_kit_settings(cx: &mut gpui::TestAppContext) {
        cx.update(|app| {
            assert_eq!(language(app), system_language(), "без настроек — язык системы, как в anvil-ui");
            set_language(app, Lang::En);
            assert_eq!(language(app), Lang::En);
            assert_eq!(crate::bootstrap::KitSettings::of(app).language, Lang::En);
            assert_eq!(tr_ctx(app, "Отмена"), "Cancel");
            set_language(app, Lang::Ru);
            assert_eq!(tr_ctx(app, "Отмена"), "Отмена");
            assert_eq!(tr_ctx(app, "нет такой строки"), "нет такой строки");
        });
    }

    #[test]
    fn lang_is_copy_and_has_native_names() {
        let lang = Lang::Ru;
        let copied = lang;
        assert_eq!(lang, copied, "Lang обязан быть Copy");
        assert_eq!(Lang::Ru.native_name(), "Русский");
        assert_eq!(Lang::En.native_name(), "English");
        assert_eq!(Lang::ALL, [Lang::Ru, Lang::En]);
    }
}
