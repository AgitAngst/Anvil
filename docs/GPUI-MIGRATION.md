# Переезд Anvil на GPUI — карта по коду

Что это: инвентарь переезда окна Anvil с egui/eframe на GPUI, снятый с кода, а не с планов.
Для каждого файла — сколько в нём прямых ссылок на egui, что в нём общего (не зависит от egui) и что
придётся воспроизвести в GPUI. Правила вида (палитра, размеры, движение, значки, доступность) — в
[ui-guideline.md](ui-guideline.md) §9, [STYLE.md](STYLE.md), [MOTION.md](MOTION.md), [ICONS.md](ICONS.md);
здесь — только техника переноса и порядок работ.

Снято с `origin/main` (`b9532af`), декабрь 2026.

## 1. Как считали

- «Прямая зависимость» — вхождение `eframe::`, `egui::`, `egui::Context`, `anvil_ui::` в тексте файла
  (grep по `crates/anvil/src/**/*.rs`, `crates/anvil-ui/src/**/*.rs`). `eframe::egui::X` даёт по единице в
  обе колонки, поэтому колонки не складываются.
- `LOC` — все строки файла, включая комментарии и тесты.
- «Общее» — код, который от egui не зависит: модели, файлы, сеть, процессы, git, форматирование текста.
  Он переезжает без правок; меняется только то, как его показывает окно.
- Числа: `crates/anvil` — 61 файл, 26 962 строки, 730 ссылок на `egui::`; из них 37 файлов в
  `src/*.rs` (14 264 строки) и 24 экрана в `src/ui/*.rs` (12 698 строк). `crates/anvil-ui` — 18 файлов,
  7 533 строки, 299 ссылок. Остальные крейты набора: `anvil-servers` 14 файлов / 3 474 строки /
  **0** ссылок, `anvil-wallpaper` 1 / 690 / **0**, `anvil-update` 7 / 1 705 / 10, `anvil-d3d` 3 / 795 / 18.

## 2. Общая картина

| Слой | Файлов | Строк | Ссылок на egui | Что это значит при переезде |
|---|---|---|---|---|
| `crates/anvil/src/*.rs` — логика | 37 | 14 264 | 0 у 29 файлов; 6114 строк в 8 файлах, и у 4 из них ссылок единицы | Модель переезжает целиком. Правятся 4 файла по-настоящему: `main.rs`, `app.rs`, `i18n.rs`, `wake.rs` |
| `crates/anvil/src/ui/*.rs` — экраны | 24 | 12 698 | все 24 | Переписываются; модели под ними остаются |
| `crates/anvil-ui` — набор | 18 | 7 533 | 4 файла чистые, 14 на egui | Воспроизводится в GPUI; чистое ядро берётся как есть |
| `anvil-servers`, `anvil-wallpaper` | 15 | 4 164 | 0 | Без правок |
| `anvil-update` | 7 | 1 705 | 10, из них 8 — в `ui.rs` | Логика без правок (`Updater::with_repaint` уже принимает замыкание), `ui.rs` переписать |
| `anvil-d3d` | 3 | 795 | 18 | Своя отрисовка egui на Direct3D 11 — при GPUI не нужен вовсе |

Вывод по объёму: переписать предстоит ~20 400 строк (экраны + набор + `anvil-update::ui`), при этом
~18 400 строк моделей (`anvil/src` без `ui/`, `anvil-servers`, `anvil-wallpaper`) остаются как есть.

## 3. `crates/anvil/src/*.rs` — 37 файлов

| Файл | Строк | `eframe` | `egui` | `Context` | `anvil_ui` | Что это и что зависит от egui |
|---|---|---|---|---|---|---|
| `main.rs` | 105 | 7 | 5 | 1 | 2 | Точка входа: `eframe::App` (`logic`, `ui`, `on_exit`, `clear_color`), `NativeOptions`, `ViewportBuilder` (заголовок, 1440×900, минимум 1040×640, значок 64×64 из `OUT_DIR`), `clear_color` из `anvil_ui::chrome`. Переписывается целиком |
| `app.rs` | 2601 | 2 | 38 | 9 | 8 | Состояние окна и все фоновые каналы. От egui: `cc.egui_ctx`, `Toasts`, `ViewportCommand` (13 видов, 22 вызова), `request_repaint_after`, чтение `i.viewport()` (фокус, свёрнутость, размеры), `input` при захвате сочетания. Модель (проекты, задачи, запуски, настройки) не зависит |
| `wake.rs` | 3 | 0 | 1 | 1 | 0 | Один тип: `Wake = Arc<dyn Fn() + Send + Sync>`. Уже отвязан от egui — в комментарии это и написано |
| `i18n.rs` | 384 | 1 | 1 | 1 | 3 | Словарь `lang/en.tsv`, ключ — русская строка. От egui только `set(ctx, …)`, который передаёт язык набору (`anvil_ui::lang`) |
| `config.rs` | 442 | 0 | 0 | 0 | 1 | `anvil.toml`, миграции, портативный режим. Единственная связь — поле `common: anvil_ui::CommonSettings` (тема, язык, обновления) |
| `deck.rs` | 371 | 0 | 0 | 0 | 1 | Модель Пульта: предметы, группы, порядок. Ссылается только на `anvil_ui::{Icon, Mark, family}` — чистые данные |
| `servers.rs` | 1790 | 0 | 0 | 0 | 1 | Модель серверов по SSH: записи, цепочки шагов, кэш модулей, `Tone` для тостов. Логика без egui |
| `tasks.rs` | 418 | 0 | 0 | 0 | 2 | Задачи глазами окна: что просит пользователь, как это становится командой cargo. Только `Tone` |
| `amber.rs` | 105 | 0 | 0 | 0 | 0 | Чтение сводки amber-admin (`admin-servers.json`) |
| `autostart.rs` | 128 | 0 | 0 | 0 | 0 | Ключ `Anvil` в `HKCU\…\Run` |
| `builds.rs` | 58 | 0 | 0 | 0 | 0 | `cache/builds.json`: из какого коммита собран exe |
| `deps.rs` | 622 | 0 | 0 | 0 | 0 | `cargo update --dry-run`, RustSec, версия Rust, свой поток |
| `engines.rs` | 227 | 0 | 0 | 0 | 0 | Godot/Unity: версия движка, собранная игра, редактор |
| `fleet.rs` | 247 | 0 | 0 | 0 | 0 | Парк серверов: TCP/HTTP-проверка, команды обновления и отката |
| `git.rs` | 266 | 0 | 0 | 0 | 0 | Состояние репозитория через `git` |
| `github.rs` | 941 | 0 | 0 | 0 | 0 | CI и выпуски по REST API, свой поток, токен из keyring |
| `guard.rs` | 415 | 0 | 0 | 0 | 0 | Страж правил проекта: только читает git и файлы |
| `hotkey.rs` | 241 | 0 | 0 | 0 | 0 | `RegisterHotKey` в своём потоке с очередью сообщений |
| `installs.rs` | 171 | 0 | 0 | 0 | 0 | Установленные версии в `%LOCALAPPDATA%\Programs` |
| `instance.rs` | 104 | 0 | 0 | 0 | 0 | Один Anvil на один `anvil.toml` |
| `jobs.rs` | 774 | 0 | 0 | 0 | 0 | Очередь cargo-задач: живой лог, ход, отмена, уведомления |
| `launch.rs` | 163 | 0 | 0 | 0 | 0 | Запуск и остановка собранных программ, занятый exe |
| `layout.rs` | 39 | 0 | 0 | 0 | 0 | «фь еу» вместо «am te»: раскладка при поиске |
| `notify.rs` | 257 | 0 | 0 | 0 | 0 | Уведомления Windows (`windows` crate, `ToastNotificationManager`) |
| `open.rs` | 66 | 0 | 0 | 0 | 0 | Проводник, терминал, VS Code |
| `procs.rs` | 167 | 0 | 0 | 0 | 0 | Какие exe запущены; `focus_window` через Win32 |
| `registry.rs` | 380 | 0 | 0 | 0 | 0 | Проекты и сведения о них из `cargo metadata` |
| `release.rs` | 322 | 0 | 0 | 0 | 0 | Выпуск: версия, `Cargo.toml`, заметки, упаковка, выкладка |
| `resources.rs` | 214 | 0 | 0 | 0 | 0 | Диски, `target`, SMART |
| `run.rs` | 30 | 0 | 0 | 0 | 0 | Внешние команды без мелькающей консоли |
| `runs.rs` | 705 | 0 | 0 | 0 | 0 | Запуски, их конец, вывод в файл, сторож процесса |
| `rustsec.rs` | 287 | 0 | 0 | 0 | 0 | Архив advisory-db, сверка на месте |
| `sources.rs` | 210 | 0 | 0 | 0 | 0 | Адреса репозиториев, клон |
| `store.rs` | 190 | 0 | 0 | 0 | 0 | Магазин: разбор архивов выпусков, `SHA256SUMS` |
| `tray.rs` | 260 | 0 | 0 | 0 | 0 | Значок в трее (`tray-icon`), меню, красная точка. От окна только замыкание `wake` |
| `work.rs` | 371 | 0 | 0 | 0 | 0 | Планы долгих задач и сессии Claude: только читает |
| `worker.rs` | 190 | 0 | 0 | 0 | 0 | Фоновый поток поиска проектов, git, процессов |

Итого: 29 файлов логики не упоминают egui вовсе (8 150 строк) — они переезжают без правок. Настоящая
работа только в четырёх: `main.rs` (запуск окна), `app.rs` (окно, команды окна, кадры), `i18n.rs` и
`wake.rs` (по одной строке). В `config.rs`, `deck.rs`, `servers.rs`, `tasks.rs` — по 1–2 ссылки на
`anvil_ui`, то есть на типы набора, а не на egui.

### Что именно делает `app.rs` с окном (13 видов команд `ViewportCommand`, 22 вызова)

- `Visible(false/true)`, `Minimized(false)`, `Maximized(true/false)`, `Focus` — спрятать в трей, показать, развернуть.
- `CancelClose` и `Close` — крестик прячет окно, а выход из меню трея и перезапуск после обновления закрывают по-настоящему.
- `WindowLevel(AlwaysOnTop)`, `Decorations(false)`, `Resizable(false)`, `MinInnerSize`, `InnerSize`, `OuterPosition` —
  это быстрый запуск: то же окно на время становится окном без рамки 640×460 поверх всех на мониторе под
  курсором (позиция считается Win32: `GetCursorPos` + `MonitorFromPoint` + рабочая область монитора).
- `RequestUserAttention(Informational)` — мигнуть, когда сборка кончилась, а окно не впереди.

## 4. Экраны `crates/anvil/src/ui/*.rs` — 24 файла

| Экран | Строк | `eframe` | `egui` | `Context` | `anvil_ui` | Что на экране |
|---|---|---|---|---|---|---|
| `mod.rs` | 519 | 1 | 24 | 4 | 7 | Каркас: `draw`/`background`, шапка, полоса состояния, маршрутизация видов, меню трея, сочетания, тосты, «О программе» |
| `page.rs` | 2258 | 1 | 146 | 2 | 6 | Страница предмета Пульта: программа, серверы и боты, Godot, Unity; журнал, версии, профили |
| `servers.rs` | 1576 | 1 | 57 | 5 | 7 | Серверы по SSH: машины, вкладки «Обзор»/«Обслуживание»/«Журнал»/«Консоль», формы модулей, пароль |
| `palette.rs` | 1300 | 1 | 89 | 3 | 6 | Палитра `Ctrl+K` и окно быстрого запуска: поиск, ранжирование, клавиатура, профили, действия Кузницы |
| `deck.rs` | 984 | 1 | 49 | 2 | 3 | Пульт: таблица предметов, Enter/Shift+Enter/Ctrl+Enter, меню строки, «недавние» |
| `project.rs` | 774 | 1 | 20 | 1 | 5 | Карточка проекта: шапка, git, версия, бинарники, вкладки |
| `release.rs` | 774 | 1 | 21 | 2 | 5 | Мастер выпуска: проверки → версия → заметки → выпуск → ход |
| `settings.rs` | 760 | 2 | 58 | 1 | 10 | Настройки: вкладки «Общее», «Пульт», «Запуск», «Движки», «Кузница»; захват нового сочетания |
| `store.rs` | 442 | 1 | 23 | 1 | 6 | Магазин: программы из выпусков, поставить, обновить, запустить, удалить |
| `deps.rs` | 415 | 1 | 25 | 3 | 3 | Зависимости: вкладка проекта, окно «Rust и зависимости», подтверждения |
| `github.rs` | 387 | 1 | 24 | 0 | 3 | CI и выпуски проекта, токен |
| `dialogs.rs` | 276 | 1 | 21 | 8 | 3 | Окна-вопросы: занятый exe, остановка, очистка сборки |
| `add_project.rs` | 272 | 1 | 14 | 1 | 4 | «Добавить проект»: GitHub, папка, адрес |
| `jobs.rs` | 268 | 1 | 35 | 0 | 2 | Задачи: строка состояния и панель лога |
| `fleet.rs` | 254 | 1 | 14 | 3 | 3 | «Парк серверов»: записи, состояние, обновление, откат |
| `resources.rs` | 233 | 1 | 8 | 0 | 3 | «Ресурсы и бюджет»: диски, SMART, размер сборок, минуты Actions |
| `sidebar.rs` | 219 | 1 | 4 | 0 | 3 | Список проектов слева и сводка под ним |
| `install.rs` | 212 | 1 | 5 | 0 | 2 | Вкладка «Установка»: версии и откат |
| `guard.rs` | 181 | 1 | 6 | 0 | 2 | Страж правил: вкладка «Правила» и настройки |
| `overview.rs` | 149 | 1 | 13 | 0 | 2 | Обзор `Ctrl+0`: все проекты сеткой карточек |
| `presets.rs` | 149 | 1 | 10 | 1 | 4 | Профили запуска: бинарник, папка, аргументы |
| `work.rs` | 148 | 1 | 8 | 0 | 2 | «Ход работы»: планы и сессии |
| `amber.rs` | 124 | 1 | 8 | 0 | 3 | Строка серверов Amber в карточке проекта |
| `demo.rs` | 24 | 1 | 3 | 1 | 1 | Витрина набора в **отдельном окне** (`show_viewport_immediate`) |

Все 24 файла рисуются egui — переписываются все. Но почти у каждого есть готовая модель в
`src/<то же имя>.rs` (`github`, `store`, `release`, `deps`, `servers`, `work`, `resources`, `fleet`,
`guard`, `install` → `installs`, `deck`, `amber`), поэтому экран — это в основном раскладка и обработка
нажатий, без повторного разбора файлов и сети.

Исключения — файлы, где логика живёт вместе с рисованием и её придётся отделять при переносе:

- `palette.rs` — ранжирование (`arrange`, `score`, `chosen_by_keys`, `move_selection`) и 6 тестов рядом
  с отрисовкой. Поиск с двумя раскладками идёт через `layout.rs`.
- `deck.rs` — порядок строк (`order`, `recent`, `groups`) держится, пока Пульт на экране; Enter
  выбирает действие по состоянию предмета.
- `page.rs` — 2 258 строк: меню действий, профили, журнал, версии, «что нового», соседи по проекту.
- `servers.rs` — консоль и формы модулей: 11 `TextEdit`, 4 `ScrollArea`, пароль SSH.

## 5. Набор `anvil-ui`: 18 файлов, сложность переноса

| Файл | Строк | `egui` | Сложность | Что переносится, а что пишется заново |
|---|---|---|---|---|
| `widgets.rs` | 2019 | 106 | **L** | 51 функция и 7 типов — весь словарь экранов. Новое: рисование, попапы, ввод, движение |
| `chrome.rs` | 278 | 27 | M | Панели шапки/полосы/бока/центра, знак программы, диалоги, общие настройки. Геометрия и отступы — числами |
| `theme.rs` | 614 | 27 | M | `Palette` — 19 цветов и флаг темы, 6 акцентов: чистые данные; заново — применение к стилю окна, шрифты, `ThemeChoice` |
| `icons.rs` | 597 | 6 | M | 58 значков в сетке 24×24: геометрия (линии, дуги, круги) — данные; заново — только `paint` в painter |
| `motion/mod.rs` | 515 | 33 | **L** | Шкала из 19 ступеней и `Motion` (переходы, кадры). Состояние живёт в `egui::Context` — нужен свой драйвер кадров |
| `motion/machine.rs` | 544 | **0** | S | Машина состояний анимированного значка — **чистый Rust, 9 тестов** |
| `motion/curve.rs` | 120 | **0** | S | Кривые `cubic-bezier` — чистый Rust, берётся как есть |
| `motion/effects.rs` | 266 | 12 | M | 15 эффектов: математика (`fn(t) -> f32`) чистая, рисование — на painter |
| `motion/widgets.rs` | 222 | 8 | M | 8 готовых анимированных виджетов (skeleton, live_dot, typing_dots, result_mark, shake, enter, changed_highlight, reveal) |
| `motion/pref.rs` | 90 | 2 | S | Флаг Windows «Показывать анимацию» (`SystemParametersInfoW`) и дешёвое перечитывание; от egui — только кэш в контексте |
| `lang.rs` | 135 | 6 | S | Словарь набора (18 пар) и `tr`; заново — где хранить язык |
| `family.rs` | 48 | **0** | S | Таблица знаков программ (7 записей) — чистые данные |
| `appicon.rs` | 125 | 8 | M | Растеризация знака в RGBA 64×64 через `epaint::Tessellator`; закраска треугольников — своя, тесселяция — egui |
| `taskbar.rs` | 105 | 2 | S | Большой значок окна через `WM_SETICON` по HWND; от egui только тип `IconData` на входе |
| `wallpaper.rs` | 100 | 9 | M | Плитка узора как `TextureHandle` с повтором; сам узор — `anvil-wallpaper` (0 egui). **Anvil его не использует** — нужен другим программам семьи |
| `demo/mod.rs` | 1244 | 36 | **L** | Витрина: 4 страницы (макет центра, элементы, Пульт, движение), свои тосты, диалоги, меню |
| `demo/motion_page.rs` | 486 | 17 | M | Вкладка «Движение»: таблица шкалы, кривые, каждая анимация вживую |
| `lib.rs` | 25 | 0 | S | Только реэкспорты — 15 имён в 6 строках `pub use`: `AppInfo`, `CommonSettings`, `Mark`, `Icon`, `Lang`, `tr`, `Accent`, `Palette`, `ThemeChoice`, `choose`, `install`, `semibold`, `set_accent`, `Kind`, `Tone` |

Что в наборе имеет не-UI ядро, переносимое как есть: `motion/curve.rs`, `motion/machine.rs`,
`motion/pref.rs`, `family.rs`, `theme.rs` (данные `Palette`/`Accent`), `lang.rs` (словарь), `icons.rs`
(координаты значков), `widgets.rs` (числа геометрии: высота кнопки 30, радиусы 4/6/10/12, отступы).
Тесты чистого ядра (кривые, машина, семейство, контраст палитры) переносятся вместе с кодом; тесты,
которые гоняют `egui::Context` с `RawInput` (меню, ползунок, «в покое кадров нет» — в `widgets.rs`,
`motion/mod.rs`, `theme.rs`, `motion/widgets.rs`), придётся переписать под новый драйвер.

## 6. Виджеты набора: 51 функция и 7 типов

| Группа | Функции | От egui нужно | Сложность |
|---|---|---|---|
| Текст и подписи (9) | `title`, `card_title`, `section_label`, `note`, `mono`, `kbd`, `badge`, `dot`, `ring` | раскладка текста (`layout_no_wrap`, `galley`), `RichText` | S |
| Кнопки (4) | `button`, `button_sized`, `icon_button`, `split_button` | `allocate_exact_size`, `Sense::click`, состояния, фокус, подсказка | M |
| Формы (7) | `switch`, `toggle`, `segmented`, `segmented_full`, `slider`, `select`, `hotkey_field` | указатель, клавиши, попап у `select`, `Motion` | M |
| Поиск (2) | `search_field`, `search_field_with_id` | `TextEdit`, фокус по `Id`, `kbd` справа | M |
| Списки и навигация (6) | `tabs`, `nav_item`, `nav_rows`, `list_row`, `source_chip`, `running_chip` | измерение подписей, `make_persistent_id`, ползунок вкладок на `Motion` | M |
| Карточки и блоки (6) | `card`, `card_frame`, `divider`, `banner`, `empty_state`, `field_row` | `egui::Frame` (заливка, рамка, скругление, отступы) | S |
| Меню (7) | `menu`, `menu_fit`, `menu_width`, `menu_item`, `menu_item_danger`, `menu_check`, `menu_separator` | 20 `Popup`, измерение подписей, стороны и края, клавиши | **L** |
| Марки (4) | `paint_mark`, `item_mark`, `mark_stack`, `chain` | painter, значки | S |
| Служебные (6) | `progress`, `spinner`, `confirm`, `focus_ring`, `key_hints`, `fill_rect` | `Motion`, диалог-попап, рамка фокуса | S–M |
| Типы (7) | `Tone`, `Kind`, `SliderFill`, `Slider`, `Toasts`, `SplitResponse`, `ChainNode` | `Toasts` — слой поверх окна и время; остальные — данные | S |

`Toasts` — отдельная строка риска: `toasts` упоминается в `app.rs` 44 раза, жизнь уведомления —
4 секунды, показ — слой с якорем справа-снизу, а когда окно спрятано — те же строки уходят в
уведомления Windows (`Toasts::since`).

## 7. Что воспроизвести в GPUI

| Что | Из чего | Объём | Заметки |
|---|---|---|---|
| Палитра и акценты | `theme.rs` | 6 акцентов × 2 темы, 19 цветов палитры с флагом темы, контраст ≥ 4.5:1 | Данные не меняются; нужен свой тип цвета и `soft`/`badge_fill`/`over` (смешение) |
| Шрифты | `theme.rs::fonts` | Segoe UI, Segoe UI Semibold (семейство `semibold`), Cascadia Mono, фолбэк | 106 вхождений `FontId`, `semibold(…)` — заголовки и главные кнопки |
| Значки | `icons.rs` | 58 значков, сетка 24×24, линия 1.7 (не тоньше 1.2 px) | Пути — числа; нужен только свой рисовальщик |
| Движение | `motion/*` | 19 ступеней шкалы, кривые, машина, 15 эффектов, 8 виджетов | Своя шкала из `docs/MOTION.md`; в покое кадров нет |
| Каркас окна | `chrome.rs` | шапка, полоса состояния, бок 260, центр с прокруткой, диалог, «О программе», общие настройки | `dialog` закрывается Esc, крестиком и щелчком мимо |
| Словарь виджетов | `widgets.rs` | 51 функция, 7 типов | См. §6 |
| Уведомления | `widgets::Toasts` | 4 с, якорь справа-снизу | Плюс связка с `notify.rs` |
| Язык набора | `lang.rs` | 18 пар + `Lang::system_language` (Win32 LANGID) | Ключ — русская строка, как у программы |
| Витрина | `demo/*` | 4 страницы, 1 730 строк | Единственный способ проверить вид по `ui-guideline.md` §10 |
| Знак для окна и exe | `appicon.rs`, `taskbar.rs` | растеризация 64×64, большой значок по HWND | **Anvil берёт PNG из `build.rs`**, поэтому модули нужны не ему, а другим программам семьи |
| Обои | `wallpaper.rs` | плитка 192, повтор | **Anvil не использует** |

## 8. Риски и блокеры

1. **Фоновая работа без окна.** Сейчас eframe зовёт `logic` каждый кадр, даже когда окно спрятано в
   трей (`main.rs`), и там живут трей, сочетание, уведомления и `App::tick`. В GPUI приложение с
   `QuitMode::Explicit` (`Application::with_quit_mode`) живёт и без окон: `App::quit` — единственный
   выход, а `QuitMode::LastWindowClosed` (по умолчанию на Windows) закрыл бы Anvil вместе с окном.
   Поэтому нужен не второй цикл, а задача на `cx.background_executor().timer(…)` (или `App::spawn`),
   которая раз в N мс делает то же, что `App::tick`, и обновляет сущности; кадры запрашиваются только
   при видимом окне. Ровно это и есть главный архитектурный пункт.
2. **Быстрый запуск — это то же окно, изменённое на ходу.** `Decorations(false)`, поверх всех,
   640×460, минимум 1040×640, `InnerSize`/`OuterPosition` (`app.rs`). Если GPUI не даёт менять рамку и
   уровень окна в рантайме — делать отдельное окно быстрого запуска (тогда два окна и общее состояние).
   Позиция считается Win32 по монитору под курсором — переносится как есть, но нужен номер монитора и
   масштаб из GPUI.
3. **Второе окно витрины.** `ui/demo.rs` открывает витрину через `show_viewport_immediate`. В GPUI —
   своё окно со своим корнем (`Demo` как отдельная сущность); «immediate viewport» аналога нет.
4. **Трей.** `tray.rs` держится на `tray-icon`, а не на egui: значок, меню, красная точка,
   пересборка меню, пока оно закрыто. Переносится почти без правок — нужны только замыкание `wake` и
   «меню открыто».
5. **Уведомления Windows.** `notify.rs` — `ToastNotificationManager` с кнопками и возвратом щелчка в окно;
   от окна не зависит. Проверить AUMID и то, что щелчок будит именно GPUI-окно.
6. **Захват сочетания клавиш.** `settings.rs` читает поток `egui::Event` (`Key`, `physical_key`,
   `Modifiers`, `Copy`/`Cut`/`Paste`), распознаёт Esc и **вырезает** нажатия из очереди, чтобы они не
   дошли до полей. В GPUI нужны события клавиш с физическим кодом и возможность их «съесть». Риск
   средний: сам `hotkey.rs` (Win32) не зависит.
7. **Доступность.** Сейчас имена и роли дают `WidgetInfo`/AccessKit в `widgets.rs::name`, фокус — `focus_ring`,
   Tab — до всего, 63 подсказки `on_hover_text`. В GPUI контракт тот же (имя, состояние, видимый фокус),
   механизм другой. Проверять тестами по образцу `motion::tests` (это записано и в `ui-guideline.md` §11).
8. **Шрифты и шейпинг.** Три семейства грузятся файлами из `C:\Windows\Fonts`, плюс фолбэк egui с
   эмодзи. Нужно повторить вес `semibold` и фолбэк, иначе поедут заголовки, `mono` в путях и IPv6.
9. **Ввод и IME.** 27 упоминаний `TextEdit` во всём коде, из них 24 — в 8 экранах: поиск в палитре,
   имя проекта, адрес репозитория, пароль SSH, многострочная консоль серверов, заметки выпуска. Нужны
   те же поля с фокусом, выделением, вставкой и IME; у полей с `Id` (`search_field_with_id`) — фокус по
   имени.
10. **Масштаб и мониторы.** `pixels_per_point` / `native_pixels_per_point` участвуют в позиции быстрого
    запуска и в текстурах обоев; окно помнит своё место (`normal: (Pos2, Vec2)`). Нужны те же
    координаты в точках, а не в пикселях, и учёт нескольких мониторов.
11. **Меню и попапы.** 23 `Popup`: меню строки, меню настроек, выбор в `select`, подтверждения. Есть
    измерение подписей и выбор стороны (`menu_fit`, `menu_width`, у последней строки меню идёт вверх).
    В GPUI — слой поверх окна; измерение текста до показа придётся делать самому.
12. **Прокрутка и длинные списки.** 19 `ScrollArea`; журнал задач и консоль серверов растут. Нужен
    виртуализированный список, иначе длинный лог начнёт тормозить.
13. **Движение.** У egui есть глобальный `animation_time`, `animate_bool_with_time_and_easing` и
    `Motion::of(ctx)` в памяти контекста, «в покое кадров нет», `--reduced`. В GPUI анимация —
    элемент: `AnimationExt::with_animation` с `Animation` (длительность, кривая, `oneshot`,
    `repeat_synced` — фаза от общего такта приложения, `with_max_fps`, `with_steps`), пружины —
    `SpringConfig`/`SpringPlayback` через `with_spring`, ручной кадр — `Window::request_animation_frame`.
    Покадрового таймлайна уровня `animation_time` нет: время задаётся каждой анимации, общего
    множителя скорости тоже нет. Флаг «не-essential анимации» — `App::reduce_motion` /
    `set_reduce_motion`; платформа его сама не выставляет (в исходниках 0.3.0 на Windows флаг не
    читается), поэтому выставлять должен Anvil — по `SPI_GETCLIENTAREAANIMATION` (`motion::pref`) и по
    своей настройке «меньше движения». `with_animation` при этом сам отдаёт конечное состояние
    одноразовой анимации (начальное — повторяющейся) и кадров не просит.
14. **Состояние в `egui::Context`.** Тема, акцент, язык, подмена палитры, `Motion`, `reduced` лежат
    временными значениями в контексте (`ctx.data_mut`) — это глобальное хранилище на всё приложение.
    В GPUI нужен свой аналог (одна сущность-настройки, читаемая всеми экранами).
15. **Первый кадр и цвет окна.** `clear_color` берёт `Palette.bg` из `eframe::Visuals`, чтобы при
    изменении размера не мелькало чужое. В GPUI — цвет фона окна при создании, с учётом палитры.
16. **Значок окна и панели задач.** Окно берёт RGBA 64×64, панель задач — `WM_SETICON` по HWND
    (`anvil-ui::taskbar`). Нужен HWND из GPUI (`raw-window-handle`); на не-Windows — свой путь.
17. **`anvil-update` и `anvil-d3d`.** У `Updater` уже есть `with_repaint` — достаточно передать замыкание
    GPUI; `ui.rs` (баннер и строка «О программе») переписать. `anvil-d3d` — своя отрисовка egui на
    Direct3D 11: при переезде не нужен, удалять или оставить как отдельный пример — решать отдельно.

## 9. Порядок переноса

Порядок — по зависимостям (что без чего не нарисуешь) и по объёму (что дешевле сделать первым, чтобы
проверять на живом).

| Этап | Что | Зачем именно так | Готово, когда |
|---|---|---|---|
| 0. Опыт | Окно GPUI 1440×900 с шапкой и полосой состояния, `Palette`, три шрифта, значок, «меньше движения» | Проверить главные неизвестные на пустом экране, до переноса экранов | Окно открывается, шапка и полосы на месте, в покое кадров нет |
| 1. Ядро набора | `theme`, `lang`, `icons`, `motion` (шкала, кривые, машина), `Toasts`, `chrome`, кнопки/подписи/карточки, `menu`, `segmented`, `tabs`, `progress`, `spinner` | 23 экрана из 24 держится на этом словаре; меню, вкладки и сегменты нужны уже каркасу | Пустой экран выглядит как в `STYLE.md`; витрина на 2 страницы |
| 2. Каркас окна | `ui/mod.rs` (маршрутизация, сочетания, тосты, «О программе»), `dialogs.rs`, `sidebar.rs` — нужны `menu`, `segmented`, `spinner`, `nav_item` | Без каркаса экраны некуда ставить | Переключение Пульт/Кузница, `Ctrl+K`, `Ctrl+,`, F5 работают |
| 3. Простые экраны | `overview`, `resources`, `work`, `amber`, `guard`, `install`, `presets` — карточки, `progress`, `spinner` | Мало виджетов (2–4 на экран), модели готовы | Экраны читают те же данные, что и сейчас |
| 4. Пульт | `deck.rs`, затем `page.rs` — нужны `menu`, поля `search_field_with_id`, `split_button`, `toggle`, `list_row` | Пульт — экран по умолчанию, страница предмета — самый большой экран (2 258 строк) | Enter/Shift+Enter/Ctrl+Enter, меню строки, журнал и версии |
| 5. Кузница | `add_project`, `fleet`, `deps`, `store`, `github`, `jobs`, `project`, `release`, `settings` — поля ввода, `switch`, `confirm`, `segmented`, `tabs`, `progress` | Здесь формы, меню и подтверждения — после того, как они есть | Все вкладки проекта и настройки применяются сразу |
| 6. Серверы | `servers.rs` — поля ввода и многострочная консоль, `select`, `menu_fit`, `switch`, `progress` | Самый насыщенный экран (11 `TextEdit`, 4 `ScrollArea`) | Машины, модули, журнал, консоль, пароль |
| 7. Палитра и быстрый запуск | `palette.rs` — `search_field_with_id`, `kbd`, `list_row`, клавиатура списка, окно без рамки | Единственное место, где меняются рамка, размер и уровень окна | `Ctrl+K` и сочетание из трея открывают одно и то же |
| 8. Витрина | `demo/mod.rs`, `demo/motion_page.rs` — все 4 страницы (макет центра, элементы, Пульт, движение) | Без неё нечем проверять вид по `ui-guideline.md` §10 | Обе темы × RU/EN, все элементы, вкладка «Движение» |

Правило проверки на каждом этапе: снимок окна до и после, обе темы, RU/EN, наименьшее окно 1040×640,
`--reduced` (всё мгновенно), контраст тестом, Tab по всем действиям.

## 10. Экран → нужные виджеты набора

Точный список `anvil_ui::widgets::*`, который каждый экран зовёт сегодня (по grep `w::`), плюс `chrome::*`.

| Экран | Виджеты набора | Сверх словаря |
|---|---|---|
| `mod.rs` | `button`, `dot`, `icon_button`, `menu`, `menu_item`, `menu_separator`, `note`, `running_chip`, `section_label`, `segmented`, `spinner`; `chrome`: `about`, `brand`, `content`, `side_panel`, `status_bar`, `top_bar` | сочетания `Ctrl+1/2/0/K/L/,`, F5, тосты, меню трея |
| `deck.rs` | `badge`, `button`, `card`, `card_frame`, `divider`, `dot`, `empty_state`, `icon_button`, `item_mark`, `list_row`, `menu`, `menu_item`, `menu_item_danger`, `menu_separator`, `mono`, `note`, `paint_mark`, `ring`, `section_label`, `source_chip` | таблица строк, клавиатура, 60-секундный кадр |
| `page.rs` | `badge`, `banner`, `button`, `card`, `card_frame`, `card_title`, `divider`, `dot`, `empty_state`, `field_row`, `icon_button`, `item_mark`, `list_row`, `menu`, `menu_item`, `menu_item_danger`, `menu_separator`, `mono`, `note`, `paint_mark`, `ring`, `search_field_with_id`, `section_label`, `source_chip`, `split_button`, `tabs`, `toggle` | журнал, профили, «что нового», соседи |
| `servers.rs` | `badge`, `banner`, `button`, `card`, `card_frame`, `card_title`, `confirm`, `empty_state`, `field_row`, `icon_button`, `list_row`, `menu_fit`, `menu_item`, `menu_item_danger`, `menu_separator`, `mono`, `nav_rows`, `note`, `progress`, `section_label`, `segmented`, `select`, `spinner`, `switch`, `tabs`, `title`; `chrome`: `dialog`; `theme`: `radius`, `semibold` | консоль, формы модулей, пароль |
| `palette.rs` | `banner`, `divider`, `kbd`, `list_row`, `note`, `paint_mark`, `search_field_with_id`, `section_label` | поиск, ранжирование, клавиатура, окно без рамки |
| `settings.rs` | `button`, `dot`, `hotkey_field`, `icon_button`, `note`, `section_label`, `segmented`, `switch`, `tabs`; `chrome`: `common_settings`, `dialog`, `setting_row` | захват сочетания, поля ввода |
| `project.rs` | `badge`, `banner`, `button`, `card`, `card_title`, `divider`, `dot`, `empty_state`, `field_row`, `icon_button`, `menu`, `menu_item`, `menu_item_danger`, `menu_separator`, `mono`, `note`, `segmented`, `spinner`, `tabs` | вкладки проекта |
| `release.rs` | `badge`, `banner`, `button`, `confirm`, `icon_button`, `mono`, `note`, `progress`, `section_label`, `segmented`, `spinner`, `switch`; `chrome`: `dialog` | шаги мастера, заметки |
| `store.rs` | `badge`, `button`, `card`, `card_frame`, `empty_state`, `field_row`, `icon_button`, `item_mark`, `mono`, `note`, `progress`, `search_field`, `segmented`, `spinner`, `title` | установка и запуск |
| `deps.rs` | `badge`, `banner`, `button`, `card`, `card_title`, `confirm`, `empty_state`, `icon_button`, `mono`, `note`, `section_label`, `spinner`; `chrome`: `dialog` | обновления, RustSec |
| `github.rs` | `badge`, `banner`, `button`, `card`, `divider`, `dot`, `empty_state`, `field_row`, `icon_button`, `mono`, `note`, `section_label`, `segmented`, `spinner` | CI, выпуски, токен |
| `dialogs.rs` | `button`, `confirm`, `dot`, `mono`, `note`; `chrome`: `dialog` | вопросы по exe и остановке |
| `add_project.rs` | `badge`, `banner`, `button`, `divider`, `empty_state`, `mono`, `note`, `search_field`, `section_label`, `spinner`, `tabs`; `chrome`: `dialog` | список репозиториев, папка, адрес |
| `jobs.rs` | `badge`, `button`, `dot`, `icon_button`, `mono`, `note`, `progress`, `section_label`, `spinner`, `tabs` | панель лога, копирование |
| `fleet.rs` | `button`, `confirm`, `dot`, `empty_state`, `icon_button`, `mono`, `note`, `section_label`, `segmented`, `spinner`, `title`; `chrome`: `dialog` | записи и команды |
| `resources.rs` | `button`, `dot`, `icon_button`, `note`, `progress`, `section_label`, `spinner`, `title` | диски, SMART |
| `sidebar.rs` | `button`, `dot`, `icon_button`, `menu`, `menu_item`, `nav_item`, `note`, `section_label` | список проектов |
| `install.rs` | `badge`, `button`, `card`, `dot`, `empty_state`, `icon_button`, `mono`, `note`, `section_label` | версии, откат |
| `guard.rs` | `badge`, `button`, `dot`, `empty_state`, `mono`, `note`, `section_label`, `spinner`, `switch` | правила проекта |
| `overview.rs` | `badge`, `card_frame`, `dot`, `empty_state`, `mono`, `note`, `title` | сетка карточек |
| `presets.rs` | `button`, `icon_button`, `menu`, `menu_item`, `note`, `segmented`; `chrome`: `dialog` | профили запуска |
| `work.rs` | `badge`, `card`, `dot`, `empty_state`, `icon_button`, `note`, `progress`, `section_label`, `title` | планы и сессии |
| `amber.rs` | `button`, `card_frame`, `dot`, `mono`, `note` | одна строка сводки |
| `demo.rs` | — | второе окно с витриной набора |

Из таблиц видно, что «дешёвые» экраны (`overview`, `work`, `amber`, `resources`, `guard`, `install`,
`sidebar`) обходятся карточкой, точкой, подписью и кнопкой — их можно переносить сразу после ядра
набора, ещё до того, как готовы меню и поля ввода.

## 11. Как проверять и чего здесь нет

- Проверка вида — по `ui-guideline.md` §10: снимки обеих тем × RU/EN, наименьшее окно, пустое состояние,
  ошибка, долгая работа, меню у последней строки, фокус Tab, `--reduced`.
- Порядок и сочетания — `ui/mod.rs` (`shortcuts`), числа — `STYLE.md`/`MOTION.md`/`ICONS.md`.
- Здесь не проверено: поведение конкретной версии GPUI (изменение рамки и уровня окна, второй экран,
  IME, AccessKit, таймеры вне окна, `uniform_list`). Эти пункты решает этап 0; до его итога оценки
  сложности в таблицах — по объёму нашего кода, а не по готовности GPUI.
- Не проверено также: снимки и вид на не-Windows (трей, уведомления, глобальное сочетание, большой
  значок сейчас Win32-only).

### 12. Общее ядро `anvil-core` (этап разделения, 14.12.2026)

Цель: одна библиотека без egui для egui-приложения (`crates/anvil`) и GPUI-оболочки
(`crates/anvil-gpui/crates/anvil-gpui-shell`); поведение и формат `anvil.toml` не меняются, логика не дублируется —
переезжает дословно, в egui-приложении остаются тонкие адаптеры на границах egui-типов.

Переезжает в `crates/anvil-core` (член корневого workspace; GPUI-workspace подключает path-зависимостью):

| Модуль ядра | Что | Откуда |
|---|---|---|
| `lang` | `Lang` (serde `lowercase`, `En` по умолчанию), `native_name`, `system_language()` (Win32 LANGID / env) | `anvil-ui::lang` (без `set_language(ctx)`/`tr(ctx)` — они остаются в наборе) |
| `theme` | `ThemeChoice {System,Light,Dark}` + `is_dark(system_dark)` | `anvil-ui::theme::ThemeChoice` |
| `i18n` | Словарь `lang/en.tsv`, `set(Lang)` без контекста, `is_english`, `t`, `count`, `ago/clock/date/when/uptime/span` и все фразы | `crates/anvil/src/i18n.rs` дословно; тест словаря смотрит исходники обоих крейтов |
| `wake` | `pub type Wake = Arc<dyn Fn() + Send + Sync>` | `crates/anvil/src/wake.rs` |
| `config` | `Config`, `CommonSettings` (тема/язык/обновления — свои типы ядра, тот же serde-формат), `ProjectSettings`, `Preset`, `DeckSettings`, `Guard/Quick/Window/RunSettings`, миграции, `load/save/path` | `crates/anvil/src/config.rs`; `common` отвязан от `anvil_ui::CommonSettings` |
| `fleet` | Данные: `Group`, `Entry`, `Probe/parse_probe`, `State`, `Status` (проверка TCP/HTTP остаётся в egui-крейте: нужна только окну) | `crates/anvil/src/fleet.rs` |
| `machine` | Данные: `Login`, `Seen`, `Machine` (+ `address/target/upsert/remove/other_ports`), `SSH_PORT` | `crates/anvil/src/servers.rs` (без `tone()` — возвращает egui-`Tone` набора; и без `Seen::from_status` — нужна `anvil-servers::status`) |
| `marks` | Чистые данные: `Icon` (58 имён), `AccentKind` (6 акцентов), `Mark`, таблица `family` (`MARKS/mark_of/neutral`) | `anvil-ui::icons::Icon` (имена) + `family.rs` + акценты `theme.rs`; рисование (`paint/shapes`, `Palette`) остаётся в `anvil-ui` |
| `deck` | Модель Пульта: `Role`, `Group`, `Item`, `Profile`, `profiles/chosen/key/order/numbered/icon_named`, сборка предметов из входов `items_from_inputs` (+`BinInput`/`ProjectInput`, `role_of`, имена, `ordered_items`, подписи групп) | `crates/anvil/src/deck.rs` (в egui остался только адаптер `worker::Project` → входы ядра; чтение проектов — `source`/`meta` ядра, egui `registry`/`engines` — фасады) |
| `deck_state` | Вид строки и «Недавно»: `look/state_text/header_line/running_chips/recent` по снимкам входа (`Copy/Tracked/InstalledState/EngineState/RecentRun`), `live=false` — честное «неизвестно» вместо спокойных веток | `crates/anvil/src/ui/deck.rs` (`look/rust_look/recent/chips`); egui-UI остался тонким адаптером снимка |
| `sections` | `Section {Deck,Forge,Settings}`, названия через словарь ядра | новое, для каркаса обеих оболочек |
| `meta` | Сведения Rust-проекта: `cargo metadata --offline --no-deps`, `Meta/Bin/BinHint`, `summarize`, `releases_repo`, gui по исходнику | `crates/anvil/src/registry.rs` (в egui остался фасад; свой `run` — маленький приватный помощник ядра) |
| `source` | Локальный источник Пульта: `scan(roots,kinds)`, `same_dir`, версии Godot/Unity с диска, `project_inputs(config)` (hidden вырезан, `no_git` — по `.git`) | `registry::scan/same_dir` + парсинг версий из `engines.rs` (egui-`engines` делегирует парсинг) |

Остаётся в egui-приложении адаптерами (`crates/anvil/src/adapter.rs`, `i18n.rs`, `wake.rs`, `config.rs` — реэкспорты):

- `i18n::set(ctx, anvil_ui::Lang)` — в ядро (`set(core Lang)`) + `anvil_ui::lang::set_language(ctx, …)`.
- `CommonSettings`_core ↔ `anvil_ui::CommonSettings` (тема/язык конвертируются), `apply(ctx)`, вызовы `install/auto/banner/common_settings/demo` — только через конвертер.
- `Mark/Icon/AccentKind` ядра ↔ `anvil_ui::{Mark,Icon,Accent}` на рисовании Пульта/палитры.
- `machine_tone(...)`, `seen_from_status(...)` — свободные функции в `servers.rs` (результат — egui `Tone` / тип `anvil-servers`).
- `fleet::check`, `deck::items/role`, `worker`, `registry`, `app`, `ui/*`, `main` — как были.

GPUI-оболочка берёт из ядра: разделы и их названия (`sections` + словарь), тему и язык
(`CommonSettings`/`ThemeChoice`/`Lang` ядра, конверсия в типы `anvil-gpui` только на виджетах),
а с шага 14.12.2026 — и Пульт: список строится тем же `items_from_inputs` + `ordered_items`,
что у egui (тот подаёт уже прочитанные находки `worker`/`registry`/`engines` адаптером).
С версии 2.0.0 на Windows без аргументов открывается рабочий профиль.
Для описанного здесь стенда явно передать `--demo` (вымышленные входы и `Config` в памяти, `--demo-empty` —
пустой Пульт). Явный `--config <path>` включает реальный read-only режим: конфиг грузит
общий загрузчик ядра, проекты и метаданные читает общий локальный источник (`source`+`meta`:
скан папок из `roots`, `cargo metadata` без сети, версии движков с диска, `hidden`);
чтение — один раз синхронно на старте, сохранения и запуска нет. Битый файл показывает
ошибку загрузки в окне и стартует с defaults ядра с пустыми roots; явно отсутствующий —
тоже с пустыми roots, без ошибки и без угадывания корней по exe (`guess_root` загрузчика
здесь не применяется: опечатка в пути `--config` не должна сканировать чужие каталоги;
дефолт egui при первом запуске не изменён). `worker` (фоновый поток, git-состояние, процессы) остаётся в egui;
для Пульта ядру нужен только факт «папка не под git» (нет `.git`). Конфиг GPUI-путь читает
один раз и разбирает общим `config::parse` (вторая половина `load`): исчезновение файла
между чтениями не может увести в угадывание корней. `cargo metadata` в GPUI-пути идёт
с `--locked --offline --no-deps` (`meta_locked`): lockfile не создаётся и не обновляется —
проверено на фикстурах с lock и без него (состав файлов до/после идентичен, хэш lock прежний;
без lock проект при `--no-deps` всё равно виден и lock не появляется). Обычный `meta`
egui-вызова не изменён.
Оболочка уже подключена к ядру: хранит `CommonSettings` ядра, названия разделов берёт из
`sections` (словарь ядра через `i18n::set` без контекста), в типы `anvil-gpui` переводит
только на виджетах. Тема ядра `System` следует внешнему виду окна GPUI
(`observe_system_theme` + `is_dark_in_window`), явный `Light`/`Dark` старше системного всегда;
старт оболочки — `CommonSettings::default()` (тема системы, системный язык), флаги
`--system|--light|--dark` и `--ru|--en` его только переопределяют. Порядок Пульта —
пересчёт `ordered_items` при каждой (пере)загрузке (пин/убранное/недавние/профиль);
стабильный кэш порядка egui-экрана (S7) остаётся особенностью egui-оболочки и в GPUI
не повторяется — задокументированное исключение паритета. Второе исключение S2:
egui `visible()` предупорядочивает проекты по времени последнего коммита, общий
источник идёт в порядке скана по пути — при полном равенстве ключей сортировки
Пульта относительный порядок строк может разойтись (сам тай-брейк общий и стабилен).
Настройки оболочки живут
в одном месте — `config.common` (переключатели правят его же; отдельного клона нет).
Дубли ключей предметов `ordered_items` не схлопывает — как стабильная сортировка
экземпляров в egui. Look (состояние/главное действие) и «Недавно» с этого шага повторяет
оболочка через `deck_state` на снимках входа: в демо снимок вымышленный и живой, в реальном
`--config` снимка нет (`live=false`) — строки показывают «неизвестно» и шапка не считает
работающих, отсутствие снимка не превращается в «не установлено». Сохранение и запуск
GPUI по-прежнему не повторяют; живой источник снимков (процессы, установки, история,
сборки, выпуски, экспорт Godot) остаётся за будущим фоновым источником оболочки.

## 13. Матрица перехода `migrate-anvil-desktop` (19.12.2026)

Состояние экспериментальной оболочки на этапе 7. Владелец строки — задача OpenSpec, отвечающая за
перенос в `anvil-gpui-shell` и проверку. Маршруты: `crates/anvil/src/app.rs`
(`Mode`, `View`, `Tab`, `open_*`), диспетчер `ui/mod.rs::draw`. В GPUI проверялся
`crates/anvil-gpui/crates/anvil-gpui-shell/src/main.rs`, а не наличие похожего виджета в наборе.
«Нет» означает, что маршрут не подключён в оболочке. Последняя колонка — критерий, не результат.

| Файл `ui/` | Вход в egui | В GPUI | Владелец | Сценарий приёмки |
|---|---|---|---|---|
| `add_project.rs` | `open_add_project` | `forge_sources` | 7.2 | Папка, URL и GitHub без токена и сети |
| `amber.rs` | Сводки проекта и обзора | `forge_special`, `forge_overview` | 7.1 | Есть данные / источник недоступен |
| `deck.rs` | `Mode::Deck` | чтение и выбор | 6.1–6.4 | T1–T14, Enter с модификаторами, прокрутка 1000 строк |
| `demo.rs` | `open_demo` | `ShellView::open_gallery`, отдельное окно `gpui_kit_gallery` | 4.4 | Закрыть витрину без изменения основной темы |
| `deps.rs` | `Tab::Deps`, подтверждение | `forge_project`, `anvil_core::deps` | 7.3 | Запрос, отмена, код выхода и журнал |
| `dialogs.rs` | Модальные подтверждения | диалоги и подтверждения в карточках | 4.2 | Отменить остановку, очистку и установку без последствий |
| `fleet.rs` | `View::Fleet`, диалоги | `forge_fleet` | 7.6 | Закрытый порт и отмена команды |
| `github.rs` | `Tab::Ci`, `Tab::Releases`, настройки | `forge_sources`, `forge_overview`, `github_token` | 7.2–7.3, 10.8 | Ошибка сети, токена и разбора ответа |
| `guard.rs` | `Tab::Rules`, настройки | вкладка проекта и отдельная проверка мастера `forge_release` | 7.4, 10.6 | Предупреждение и запрет выпуска |
| `install.rs` | `Tab::Install` | вкладка проекта, `forge_store`, страница программы | 7.5, 10.6 | Смена версии, откат, занятый файл |
| `jobs.rs` | Панель Ctrl+L, статус | `forge_jobs`, вкладка проекта, переход в VS Code | 7.3, 10.7 | Завершить скрытую задачу и открыть журнал |
| `mod.rs` | `Mode::Deck`, `Mode::Forge`, скрытие, шапка | каркас, разделы, `desktop_tray`, `desktop_notify`, `desktop_update` | 3.1, 4.2, 9.1 | Ctrl+1/2, F5, фокус после Esc, возврат из трея |
| `overview.rs` | `View::Overview` | `forge_overview` | 7.1 | Ctrl+0 при пустом и полном списке |
| `page.rs` | `open_page`, `deck_view.page` | `program` | 6.3 | T15, остановка, повтор, журнал и версии |
| `palette.rs` | Ctrl+K, `quick` | палитра команд и программ, `desktop_quick` | 4.2, 9.2 | Одно окно, Esc возвращает фокус и рамку |
| `presets.rs` | `presets_for` | выбор и редактор на странице программы (`program.rs`) | 6.2 | Добавить профиль, сменить источник, отменить, сохранить, удалить |
| `project.rs` | `View::Project`: Commits, Changes, Ci, Releases, Install, Deps, Rules, Notes | `forge_project`, 4 + 8 вкладок (Install и Deps только для Rust) | 7.3, 10.6 | Восстановить проект и вкладку |
| `release.rs` | Мастер выпуска | `forge_release` | 7.4 | Пройти до запрета без публикации |
| `resources.rs` | `View::Resources` | `forge_resources` | 7.1 | Нет SMART, папка сборки отсутствует |
| `servers.rs` | `View::Servers`, диалоги | `ForgeServers`, `server_*`, общее ядро `anvil_core::servers` | 8.1–8.3 | Обрыв соединения, журнал без пароля; [стенд](SERVERS.md) |
| `settings.rs` | `settings_open`, Ctrl+, | пять вкладок | 5.4 | Сохранить и перечитать, обработать отказ записи |
| `sidebar.rs` | Список проектов Кузницы | проекты и разделы | 4.2 | Выбрать проект из обзора и вернуться |
| `store.rs` | `View::Store` | `forge_store` | 7.5 | Отказ при неверной сумме, очередь обновлений |
| `work.rs` | `View::Work` | `forge_work` | 7.1 | Пустые и повреждённые данные |

В `--config` разрешено чтение метаданных через Cargo и Git. Запись, сеть,
поиск токена, SMART и команды машин требуют доступного для записи `--working`.
Список источников магазина строится по подключённым проектам. Вкладки проекта
запоминаются в окне, очередь сборок общая. Проверки мастера выпуска запускаются
вручную; перед исполнением повторно сверяются правила, состояние Git и файлы плана.
В демо фоновые данные вымышлены, выпуск отключён. Результаты на изолированных
профилях: [серверы](SERVERS.md), [Windows](GPUI-WINDOWS.md),
[общая приёмка](GPUI-ACCEPTANCE.md).

### Что осталось от прежних изменений

Сверка исходников и открытых пунктов `openspec/changes/*/tasks.md`, без изменения их статуса.
Номера слева от стрелки относятся к исходному изменению, справа — к новому плану.

| Изменение | На что опираемся | Незакрытые пункты → проверка или условие |
|---|---|---|
| `gpui-pilot` | `tools/gpui-pilot`, `tools/measure_gpui.ps1` | 4.1 → два монитора с разным DPI; 4.2–4.3 → трей и сочетание на стенде (9); 4.4 → нужен Linux с Wayland/X11 и IME; 4.5 → две машины, старт, ресурсы, прокрутка и размер; 4.6 → диктор и контраст; 4.7 → решение владельца по пилоту |
| `gpui-kit` | Отдельный workspace, `a11y.rs`, `gpui-kit-gallery` | 0.4 → формальное решение по составу workspace; 4.4 → UIA и диктор; 5.3 → клавиатура и меню у края; 5.5 → отчёт с кодами выхода; 6.1 → интеграция 4–9; 6.2 → отдельная команда на теги, выпуск и CI |
| `gpui-widgets-slider` | `slider.rs`, `examples/slider.rs` | Нет открытых; регрессия в 4.1 |
| `gpui-widgets-chips` | `chips.rs`, `fields.rs`, `examples/chips.rs` | 2.3 → снимки, UIA и Tab; 4.1 → проверить сцену витрины и чипы Пульта (4.1, 6.1); 4.2 → сверка версий и передачи дел, теги отдельно |
| `gpui-chrome-marks` | `chrome.rs`, `appicon.rs`, `family.rs` | Нет открытых; проверка в каркасе 4.2 |
| `gpui-motion-effects` | `motion/effects.rs`, `motion/widgets.rs` | Нет открытых; проверка уменьшенного движения 4.3 |
| `gpui-os-surface` | `taskbar.rs`, `wallpaper.rs` | 5.3 → значок в Alt+Tab и на панели задач, узор в настоящем окне |
| `gpui-minor-parity` | `palette.rs`, `lang.rs`, `benches/kit_parity.rs` | 2.3 → запустить витрину; 4.1 → сверка версий и передачи дел, теги отдельно |
| `gpui-deck-data` | `deck_state.rs`, `source.rs`, `--config` | 5.4 → проверка сохранения, настроек, живых данных и запуска (5–6); вид строк и «Недавно» уже в ядре |
| `decouple-ui-wake` | `anvil-core/src/wake.rs`, адаптер `anvil/src/wake.rs` | 2.4 и 3.6 → сверить историю слияния и решения о CI и выпуске 1.3.0; не выпускать старую версию автоматически |
| `desktop-platform` | `windows.rs`, `unsupported.rs` | 2.2 → проверить автозапуск и фокус на изолированном профиле Windows (2.1) |

### Эталон egui: изолированные профили (задача 1.3)

Проверка Windows, Anvil 1.4.0, release. У каждой сцены отдельные exe, портативный
`anvil.toml`, каталоги данных и кэш. Окно для снимка и замера выбирается по PID,
видимости и размеру: `MainWindowHandle` мог указывать на служебное окно 18×18.
Каталог с `cargo.exe` из активного toolchain должен быть в PATH дочернего процесса.
Проверять число строк на снимке: отсутствие Cargo тоже даёт пустой Пульт.

| Профиль | Наблюдение | Состояние тестового файла после закрытия |
|---|---|---|
| Пустая папка | Пустой Пульт, предложение добавить папку | Без изменений |
| Один пакет с 4 оконными бинарниками | 4 программы, ни одна не установлена и не запущена | Без изменений во всех 8 запусках |
| `selected` указывает на пропавший проект | Пустой Пульт, нет вымышленной строки запуска | Без изменений |
| Повреждённый TOML | Пустой Пульт, сообщение об ошибке разбора | **Заменён настройками по умолчанию** при первом закрытии в трей |

Последнее поведение нельзя переносить. В `app.rs::window_tick` первая подсказка о трее
вызывает `save()` даже после ошибки загрузки. Проверка для 3.2 и 5.4: сравнить исходные
байты после закрытия в трей, повторного показа и выхода, а не только после разбора.

Эталон одного приложения, не итоговое сравнение. Окно 1800×1125 физических пикселей,
английский язык, тёмная тема. Медианы 8 последовательных запусков заполненного профиля:
до видимого основного окна 753,26 мс (опрос каждые 10 мс), рабочий набор 314,72 МиБ,
приватные байты 552,26 МиБ, CPU 0,94% одного ядра за 5 с после 15 с стабилизации.
Размер exe 33 124 352 байта. Перед каждым стартом и после завершения сверяли состав,
время изменения, размер и хэши файлов стандартного каталога данных Anvil — изменений нет.

Отдельная сцена: 1000 оконных бинарников, стрелки вниз/вверх по 30 нажатий, интервал
50 мс, 20 с, PresentMon 2.6.1, `MsBetweenPresents` без отброшенных кадров и двух секунд
по краям. По 818 интервалам p95 — 25,237 мс. На промежуточном снимке первая строка
сменилась с 1 на 16. Пробу колеса без видимого перемещения не учитывать.
Снимки профилей (`scene.png`, для прокрутки также `mid.png`), `full/verified.csv` и
CSV PresentMon для PID 88324 хранятся вне репозитория в `Anvil-scratch/migrate-13`.
Для приёмки 10.3 повторить замеры обеих сборок с чередованием порядка запусков.

## 14. Граница команд и событий

`anvil-core` не открывает окно. `navigation::Navigation` принимает выбор режима,
проекта, профиля и страницы. egui передаёт снимок выбора и применяет результат;
прокрутка и фокус остаются в оболочке. `config::load_working` разрешает
`save_guarded` только при успешной загрузке или отсутствии файла. Ошибка чтения
или разбора блокирует и служебные сохранения, включая подсказку при закрытии
в трей. `load_readonly` не разрешает запись даже после успешной миграции.

`launch` определяет выбор экземпляра, защиту от повторного запуска и результат
остановки. Исполнитель приложения вызывает `runs` и платформу. События `Started`
и `Exited` обновляют `History` по идентификатору; приложение хранит полные записи
для `runs.json`, выбирает уведомление и обновляет представление.

`session::Session` связывает `worker` и `jobs` с одним `Wake`. Команды поиска,
обновления и получения изменений порождают поколения; ответ старше последнего
принятого не применяется. Снимок процессов хранится в `SnapshotSlot`.
Очередь задач различает ожидание, выполнение и завершение; отмена возможна
до старта. Сначала событие попадает в канал, затем вызывается `Wake`, так что
скрытое окно может забрать результат позднее. GPUI пока читает снимки и не
запускает этот рабочий цикл.

Проверка границы: `cargo tree -p anvil-core -e normal` и
`cargo tree -p anvil-platform -e normal` по отдельности, без фич приложения.
В обоих деревьях нет egui, GPUI, winit, wgpu и tray-icon.

### Проверка этапов 2–4 (20.12.2026)

На Windows проверены конфликт и освобождение сочетания, пересоздание значка,
доставка событий и аргументов WinRT через тестовый канал, два процесса с общим
и разными путями настроек. Для неполных реализаций проверены общие заглушки
на Windows, отдельно — сборка платформы без фич и Linux Clippy. Реального
запуска на Linux/macOS не было. Ручная проверка автозапуска отложена.

Оболочка и витрина: RU/EN × светлая/тёмная, системная тема, страница движения
с `--reduced`, обычный размер и минимум Windows при масштабе 125%.
В окне проверены Ctrl+K, фильтр, Enter, Esc, Ctrl+запятая, F5, Tab,
«О программе» и оба входа в витрину. После смены витрины с тёмной английской
на светлую русскую и закрытия основное окно сохранило тему, язык и акцент.
`anvil-ui` отдельно собирается с `--no-default-features` без `demo`.

### Проверка этапа 5: рабочая сессия и настройки (20.12.2026)

Живые прогоны на выдуманных временных профилях (Windows): оба порядка
egui → GPUI и GPUI → egui на одном файле — второй запуск выходит, владелец
получает фокус (23 проверки без FAIL); `--config` валидный, битый и
отсутствующий не пишет ничего; `--demo` и `--demo-empty` не создают файл;
битый рабочий TOML у обеих оболочек сохраняет исходные байты; значение
автозапуска только читалось и не изменилось (ручная проверка 2.1 по-прежнему
отложена). Экран настроек вживую: смена темы и языка и удаление папки корней
записались в файл, перезапуск GPUI и возврат на egui показали те же значения
(снимки RU/EN). Режимы — в [PLATFORM.md](PLATFORM.md).

### Проверка этапа 6: Пульт и страница программы (20.12.2026)

- T1–T14: тесты ядра и оболочки покрывают порядок, роли, профили, скрытые
  предметы, неизвестное состояние без снимка, «Недавно» и чтение TOML.
  `--working` берёт снимок процессов и установок вне потока окна. F5 повторяет
  обход проектов; периодическое обновление не запускает `cargo metadata`.
- Windows, изолированные корни, APPDATA и LOCALAPPDATA: установить вымышленную
  программу с двумя версиями и профилями обычного и аварийного запуска.
  Два быстрых Enter из поиска дали одну запись счётчика и один PID (T15).
  Профиль с кодом 101 дал отметку падения, повтор — новую запись того же профиля.
  После возврата к обычному профилю через меню программа снова заработала.
  Проверены чип, версии, история после перезапуска, мягкий запрос остановки,
  тайм-аут и отдельное подтверждение принудительной остановки (`stopped`).
- Ctrl+Enter собрал и запустил тестовый Rust-бинарник (`from_code`, код 0),
  Shift+Enter открыл проект в Кузнице. В списке из 1000 вымышленных программ
  и контрольной строки 20 нажатий вниз прокрутили выбор до Bulk0020, поиск
  `bulk0999` оставил одну строку. Виртуализация — `uniform_list`.
- Для проверки переключения запустить отдельную оконную пробу вне Anvil,
  вернуть фокус Пульту и нажать Enter на работающей строке. На Windows
  `GetForegroundWindow()` совпал с дескриптором окна пробы.
- Границы: установка из магазина, экспорт Godot из исходников и запуск Unity здесь
  не проверены и не считаются готовыми. Штатная оболочка — egui.

### Проверка этапа 7: Кузница (20.12.2026)

- Windows, изолированный `--working`, два проекта: открыты сводка, задания,
  выпуск, источники, зависимости, добавление проекта, обзор, ход работы,
  ресурсы, парк и магазин. У проекта без Git мастер показал запрет перехода;
  тесты и Clippy до нажатия кнопки не запускались.
- В `--demo` просмотрены обзор, ход работы, ресурсы, парк и магазин в RU/EN
  и обеих темах. С эталоном egui сверены состояния карточек: ветка и изменения,
  статус CI, наличие сводки, диски и лимит, пустые и заполненные планы.
  Недоступную сводку и состояния специализированной карточки проверяют
  `forge_special::tests`, `forge_overview::tests` и `anvil_core::amber`.
- Тесты `github` и `sources` используют подмены для отсутствующего токена,
  отказа авторизации и обрыва сети. `jobs` проверяет прогресс, журнал, код выхода
  и отмену дерева дочерних процессов на тестовом исполнителе. `forge_project`
  проверяет возврат к вкладке каждого проекта.
- `guard`, `release` и `forge_release` проверяют предупреждение, блокировку,
  изменение плана и остановку сценария при ошибке. Публикация и отправка тегов
  не выполнялись. `store` проверяет ошибку суммы, обновление локальными архивами
  и откат. `fleet` использует локальный слушатель, закрытый порт и подмену
  подтверждения и отмены; рабочие машины не затрагиваются.
- Границы: в обзоре нет общей индикации отчётов зависимостей и правил, в парке
  нет дополнительных строк из специализированной сводки. Отдельные вкладки
  истории коммитов и изменений egui в GPUI представлены сводкой. Из журнала
  нельзя перейти к строке в редакторе. Реальный GitHub и загрузка из сети
  в этих проверках не использовались.

## Журнал

- 13.12.2026 — первая версия, снята с `main` (`b9532af`): перепись 37 файлов логики, 24 экранов и
  18 файлов набора, риски и порядок этапов.
- 13.12.2026 — правка по ревью: бок 260 по `ui/mod.rs`; движение и фоновая работа описаны по исходникам
  GPUI 0.3.0 (`request_animation_frame`, `AnimationExt`/`SpringConfig`, `App::reduce_motion`,
  `QuitMode::Explicit`); в этапах названы нужные виджеты, убран повтор `sidebar`, у витрины — 4 страницы;
  перечислены все реэкспорты `anvil-ui/src/lib.rs`.
- 14.12.2026 — общее ядро `anvil-core` (§12): оболочки берут настройки, язык и разделы
  из ядра; тема оболочки следует системе при выборе `System`, явный выбор старше её.
- 14.12.2026 — Пульт GPUI-оболочки на общем источнике с egui (§12): сборка предметов
  (`role_of`, имена, `items_from_inputs`, `ordered_items`) переехала в ядро дословно,
  egui-`deck::items` стал адаптером; оболочка показывает демо-входы в памяти
  (`--demo-empty` — пустой Пульт), реальный конфиг не читает, не пишет и не запускает.
- 14.12.2026 — остаток P1: одно чтение явного `--config` через общий `config::parse`
  (без окна между чтениями в `guess_root`) и `--locked` у metadata в GPUI-пути.
- 14.12.2026 — исправление P1 по решению A: явно отсутствующий `--config` даёт пустые
  roots и пустой Пульт без угадывания корней (дефолт egui не изменён); S2-исключение
  порядка зафиксировано в спеке.
- 14.12.2026 — реальный read-only источник Пульта (§12, модули `meta`/`source`):
  `--config <path>` грузит настоящий конфиг общим загрузчиком и читает проекты тем же
  кодом, что egui (`scan`+`cargo metadata` без сети+версии движков); демо остаётся
  режимом по умолчанию. T13 исправлен по ревью: на демо-этапе был доказан только
  загрузчик ядра, живое чтение доказано теперь (ошибка в окне + контрольный валидный файл).
- 14.12.2026 — T10/T11 (`deck_state`): вид строк и «Недавно» переехали в ядро дословно по
  egui-эталону (`reports/deck-state-parity.md`), egui-`look`/`recent`/`chips` — адаптеры;
  GPUI показывает их на вымышленном демо-снимке, в `--config` без снимка — «неизвестно»
  вместо ложных спокойных состояний; запуск/`seen`/сохранение по-прежнему только egui.
