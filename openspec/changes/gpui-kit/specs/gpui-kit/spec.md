# Spec Delta

## Purpose

Набор компонентов `anvil-gpui` для GPUI: единый словарь вида для программ семьи Anvil во время переезда
окна с egui — палитра, значки, движение, доступность и компоненты первого этапа с витриной.

## ADDED Requirements

### Requirement: Independent crate, own workspace
Крейт `anvil-gpui` SHALL жить в `crates/anvil-gpui` отдельным Cargo workspace со своим `Cargo.lock` и
закреплённым toolchain stable 1.100.1 и SHALL NOT менять `crates/anvil-ui`, корневой workspace, его lock,
версии набора и приложения.

#### Scenario: Independent build
- **WHEN** крейт собирают и проверяют из своей папки
- **THEN** собираются только его пакеты, а корневой workspace Anvil и его lock остаются байт в байт прежними

#### Scenario: Old consumers untouched
- **WHEN** изменение применено
- **THEN** в `crates/anvil-ui` нет правок, а версии в корневом `Cargo.toml` и `crates/anvil/Cargo.toml` не изменились

#### Scenario: Separate tag line decided
- **WHEN** набор выпускают для программ-потребителей
- **THEN** он выходит отдельной линией `gpui-kit-v*` рядом с `kit-v*`, и тег ставится только по команде владельца

### Requirement: Semantics by construction
Единственный публичный конструктор каждого интерактивного компонента SHALL требовать имя для диктора и
сам ставить `id`, роль, фокус и остановку Tab; конструктор SHALL NOT создавать узел без роли или без имени,
а декоративный элемент SHALL помечаться явно.

#### Scenario: Button in the tree
- **WHEN** экран с кнопками, полями и пунктами меню построен
- **THEN** у каждого интерактивного узла в дереве доступности есть роль, непустое имя и своя остановка Tab

#### Scenario: Decorative marked explicitly
- **WHEN** элемент помечен декоративным
- **THEN** он не появляется как интерактивный узел и не попадает в цикл Tab

### Requirement: Palette and tokens only
Компоненты SHALL брать цвета только из 19 токенов `Palette` (включая `accent`, `on_accent`,
`accent_text`), которые заполняют 6 акцентов (`fill` / `on_fill` / `text` на тему), по `docs/STYLE.md`,
SHALL NOT вводить новые цвета, и каждая пара «текст — фон» SHALL держать контраст не меньше 4.5:1 в обеих
темах и со всеми шестью акцентами.

#### Scenario: Both themes
- **WHEN** тему переключают на ходу
- **THEN** все компоненты меняют цвета без перезапуска и без цветов, заданных числами

#### Scenario: Contrast test
- **WHEN** прогоняется тест контраста
- **THEN** каждая пара «текст — фон» проходит порог 4.5:1 для обеих тем и всех акцентов

### Requirement: STYLE colour tables stay in sync
Тест SHALL читать таблицы цветов `docs/STYLE.md` и сверять каждый hex с обоими наборами — `anvil-ui` и
`anvil-gpui` — по образцу теста шкалы `scale_is_documented`, чтобы расхождение hex не прошло молча.

#### Scenario: Hex drift caught
- **WHEN** hex токена или акцента в одном наборе разошёлся с таблицей `docs/STYLE.md`
- **THEN** тест падает и называет разошедшийся токен или акцент и тему

#### Scenario: New colour needs both rows
- **WHEN** в таблицу `docs/STYLE.md` добавлен новый цвет
- **THEN** тест требует его hex в обоих наборах и пару в тесте контраста

### Requirement: Motion from the kit scale
Движение SHALL брать числа только из шкалы `docs/MOTION.md` (19 ступеней и `STAGGER`) и те же кривые,
повторяющиеся анимации SHALL синхронизироваться по общему такту (`repeat_synced`, `synced_animation_epoch`),
а «меньше движения» SHALL приходить из системной настройки Windows (`SPI_GETCLIENTAREAANIMATION`) через
`App::set_reduce_motion`.

#### Scenario: Reduced motion
- **WHEN** «Показывать анимацию» в Windows выключено
- **THEN** переходы мгновенные, ожидание стоит, и кадры на движение не запрашиваются

#### Scenario: Idle
- **WHEN** никакой процесс не идёт и ввода нет
- **THEN** набор не просит кадров и окно остаётся в покое

### Requirement: First-stage components and gallery
Набор SHALL предоставлять компоненты первого этапа — кнопки, поля, меню, вкладки, сегменты, полосу хода,
крутилку, строку списка, боковую панель, строку состояния, диалог, подтверждение, окно ввода, тосты,
клавиши, переключатель, выбор и раздельную кнопку — с числами `docs/STYLE.md`, и SHALL показывать каждый
на витрине в обеих темах и на RU/EN.

#### Scenario: Gallery covers the stage
- **WHEN** витрина открыта
- **THEN** на ней есть каждый компонент этапа, а тема и язык переключаются на самой странице

#### Scenario: Numbers match the style
- **WHEN** компонент построен
- **THEN** его высоты, скругления и отступы совпадают с таблицами `docs/STYLE.md`

### Requirement: Accessibility tree check
Витрина SHALL давать проверку, которая снимает дерево доступности (`Window::debug_a11y_tree_json`) и
удостоверяется, что у каждого интерактивного узла есть роль и непустое имя, а число остановок Tab совпадает
с числом видимых управляющих элементов.

#### Scenario: No silent gaps
- **WHEN** проверка дерева проходит по странице компонентов
- **THEN** она падает на узле без роли или без имени и на расхождении числа остановок Tab

#### Scenario: Narrator path stays manual
- **WHEN** проверяют чтение имён системным UI Automation
- **THEN** прогон остаётся ручным чек-листом: без рабочего стола он не автоматизируется

### Requirement: Checks on the pinned toolchain
`fmt`, `clippy -D warnings` и тесты SHALL гоняться компилятором stable 1.100.1 без `RUSTC_BOOTSTRAP`, а
тесты не-UI части — контраст палитры, сверка hex с `docs/STYLE.md` в обоих наборах, соответствие шкалы
движения `docs/MOTION.md`, кривые и полнота словаря RU/EN — SHALL входить в набор тестов.

#### Scenario: Toolchain named
- **WHEN** проверки прогоняются
- **THEN** в отчёте стоит вывод `rustc --version` и код выхода каждой команды

#### Scenario: CI exception explicit
- **WHEN** набор проверяют на первом этапе без задания CI
- **THEN** `design.md` и `docs/GPUI-KIT.md` называют это явным исключением из правила `openspec/config.yaml`
  (fmt 120, clippy -D warnings, тесты Windows+Linux) с причинами: корневой CI вложенный workspace не увидит,
  а Linux-сборка GPUI требует Wayland/X11/xkbcommon/Vulkan

#### Scenario: Scale drift caught
- **WHEN** число в шкале движения разошлось с таблицей `docs/MOTION.md`
- **THEN** тест падает и называет разошедшуюся ступень
