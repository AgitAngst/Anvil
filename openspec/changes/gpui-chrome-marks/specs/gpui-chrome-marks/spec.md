# Spec Delta

## Purpose

Перенос из egui-набора в `anvil-gpui` знака программы и бренда, диалога «О программе»,
общих настроек семьи, растеризованного значка приложения и таблицы знаков семьи — без экранов
Anvil и без дублирования bootstrap.

## ADDED Requirements

### Requirement: App mark and brand keep the source geometry
`AppMark` SHALL рисоваться квадратом `accent` с радиусом 25 % стороны и значком `on_accent`,
утопленным на 21 % с каждой стороны; `Brand` SHALL ставить знак 28 и название полужирным 16
через 2 px. Цвета SHALL браться только из переданной `Palette`, новых цветов не вводится.

#### Scenario: Mark geometry is tested on numbers
- **WHEN** прогоняются тесты крейта
- **THEN** радиус и сторона значка для 28 и 56 равны числам `app_mark` из `anvil-ui` (25 % и 58 %)

#### Scenario: Decorative sign
- **WHEN** знак стоит в шапке
- **THEN** у него нет узла доступности и остановки Tab, а имя программе даёт `Brand` и ориентир `TopBar`

### Requirement: About dialog reuses the kit Dialog
`About` SHALL собираться поверх `crate::dialog::Dialog` шириной 400 с именем из словаря набора и
SHALL показывать знак 56, название полужирным 20, версию, tagline, кнопку «Проверить обновления»,
строку состояния обновлений, ссылку на исходный код только при непустом `repository` и строку
«Часть семьи Anvil». Закрытие, ловушка Tab и возврат фокуса SHALL держать `Dialog`, а не новый код.

#### Scenario: About fields
- **WHEN** диалог собран из `AppInfo`
- **THEN** на экране те же тексты и числа, что у `chrome::about` в `anvil-ui`, на языке `lang`

#### Scenario: No repository — no link
- **WHEN** `AppInfo.repository` пуст
- **THEN** ссылки в диалоге нет, остальные строки на месте

### Requirement: CommonSettings is compatible with KitSettings bootstrap
`CommonSettings` SHALL иметь поля `theme: ThemeChoice`, `language: Lang` и `accent: AccentChoice`
с теми же сериализованными именами, что у `KitSettings` ветки `gpui/bootstrap`, и SHALL отдавать
тройку без преобразований. Умолчания SHALL совпадать с egui: тема системы, язык системы,
проверки включены, пред-выпуски выключены. Изменение реализует только данные и элемент раздела;
глобальное состояние и запуск окна SHALL NOT дублироваться.

#### Scenario: Triple carries over
- **WHEN** вид передаёт настройки в запуск bootstrap
- **THEN** `theme`, `language`, `accent` переходят теми же типами, а палитра равна
  `Palette::new(dark, accent.accent())`

#### Scenario: Serde round trip
- **WHEN** фича `serde` включена и настройки сериализованы
- **THEN** JSON содержит `theme`/`language`/`accent` строчными именами, а отсутствующие поля
  восстанавливаются из умолчаний

### Requirement: Common settings section is controlled
`CommonSettingsSection` SHALL показывать сегменты темы (с значками монитора, солнца и луны),
языка (самоназвания) и акцента (шесть фирменных цветов) в строках `SettingRow` и переключатели
«Проверять при запуске»/«Предлагать пред-выпуски» под подписью «Обновления»; переключатель
пред-выпусков SHALL быть отключён, пока выключена проверка. Обработчики SHALL сообщать новое
значение ровно один раз на смену, значение хранит вид программы.

#### Scenario: Immediate control
- **WHEN** пользователь выбирает тему, язык, акцент или переключает флаг
- **THEN** обработчик вида получает новое значение; повторный выбор текущего события не даёт

#### Scenario: Prerelease gated
- **WHEN** проверка обновлений выключена
- **THEN** переключатель пред-выпусков виден, но не действует и не фокусируется

### Requirement: App icon image format is preserved
`appicon::rgba` SHALL возвращать RGBA без предумножения длиной `size*size*4` от тёмного свотча
акцента: квадрат со скруглением 22 % стороны, значок утоплен на 19 %. `icon_data` SHALL отдавать
тот же образ 64×64 с полями `rgba`/`width`/`height`.

#### Scenario: Corner and edge
- **WHEN** образ 32×32 разобран по пикселям
- **THEN** угол прозрачен, середина края залита `accent.dark.fill`, линии значка — `on_fill` тем же свотчем

### Requirement: Family marks table is unchanged
`family` SHALL содержать `Mark`, таблицу `MARKS` из семи бинарников семьи с теми же акцентами и
значками, что в `anvil-ui`, `mark_of` со срезом `.exe` и сравнением без учёта регистра и
`neutral` без акцента.

#### Scenario: Known and unknown binaries
- **WHEN** спрашивают `amber-desktop.exe`, `Anvil` и чужой бинарник
- **THEN** ответы — `Chat`/`VIOLET` и `None`, как в исходном тесте egui-набора

### Requirement: Scope limits
Изменение SHALL NOT трогать `crates/anvil`, `crates/anvil-core`, оболочку приложения, версии и
`HANDOFF.md`; опубликованные компоненты набора SHALL NOT меняться. В общих файлах (`lib.rs`,
`Cargo.toml` крейта) допускаются только минимальные дополнения.

#### Scenario: Diff review
- **WHEN** смотрю diff ветки
- **THEN** нет правок вне `crates/anvil-gpui/**`, `openspec/changes/gpui-chrome-marks/**` и
  дополнения `docs/GPUI-KIT.md`; `anvil-ui` не изменён
