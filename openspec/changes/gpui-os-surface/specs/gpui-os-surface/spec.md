# Spec Delta

## Purpose

Системная поверхность набора `anvil-gpui`: большой значок окна на панели задач и повторяющийся узор
фона — перенос двух egui-модулей `anvil-ui` (`taskbar`, `wallpaper`) на GPUI 0.3 с теми же числами,
правилами и именами.

## ADDED Requirements

### Requirement: Big window icon on the taskbar

Модуль `taskbar` SHALL предоставлять `window_handle(&Window) -> Option<isize>` и `TaskbarIcon`
(`new`, `set(Option<&RenderImage>)`). На Windows `set(Some(кадр))` SHALL ставить кадр большим
значком окна, `set(None)` — возвращать значок exe; прежний `HICON` SHALL уничтожаться после
постановки нового. Вне Windows те же сигнатуры SHALL быть пустыми (`None`/no-op).

#### Scenario: Frame becomes the big icon

- **WHEN** программа с живым окном зовёт `taskbar.set(Some(&frame))`
- **THEN** Windows показывает этот кадр большим значком окна (панель задач и Alt+Tab), а предыдущий
  свой `HICON` уничтожен

#### Scenario: Resting frame returns the exe icon

- **WHEN** программа зовёт `taskbar.set(None)` после кадра, а затем ещё раз
- **THEN** большим значком снова становится значок exe, второй вызов ничего не меняет

#### Scenario: No window, no calls

- **WHEN** `TaskbarIcon` создан из `None` или `Some(0)`
- **THEN** `set` с любым кадром не вызывает Win32 и не паникует, а вне Windows `window_handle`
  возвращает `None` для любого окна

#### Scenario: Raw handle past GPUI's own handle

- **WHEN** `window_handle` вызывается с `&Window` GPUI
- **THEN** возвращается сырой HWND (через `HasWindowHandle` по полному имени), а не ручка сущности
  GPUI, которую отдаёт встроенный `Window::window_handle()`

### Requirement: Wallpaper tile as a GPUI image

Модуль `wallpaper` SHALL реэкспортировать `Pattern`, `STRENGTH`, `TILE`, `mix` и `tile` из
`anvil-wallpaper` и предоставлять `image(pattern, scale, bg, ink)` — непрозрачную плитку
`TILE * scale` пикселей в BGRA-кадре `RenderImage` (фон `bg`, узор `ink`, смешение тем же
`mix(..., STRENGTH)`, что в egui). `title(pattern, lang)` SHALL давать названия из `Pattern`
на языке набора.

#### Scenario: Tile at screen scale

- **WHEN** `image(Pattern::Amber, 1.5, bg, ink)` построен на экране 150 %
- **THEN** кадр имеет сторону 288 пикселей, альфа везде 255, а ярчайшие R и B не превышают
  `mix(bg, ink, STRENGTH)` по своим каналам

### Requirement: Cached tiles keyed by pattern, colours and scale

`Tiles::get(scale, pattern, bg, ink)` SHALL возвращать `None` для `Pattern::Plain` и иначе —
плитку по ключу (узор, RGBA фона, RGBA узора, масштаб ×100 округлённо); та же четвёрка SHALL
давать тот же `Arc<RenderImage>`, а смена любого поля — другую плитку. Масштаб передаёт
вызывающий (аналог `pixels_per_point` в egui), набор окно не спрашивает.

#### Scenario: Repeat call reuses the tile

- **WHEN** ленту рисуют дважды с теми же узором, цветами и масштабом
- **THEN** оба вызова возвращают один и тот же `Arc` (плитка не перестраивается)

#### Scenario: Theme switch rebuilds

- **WHEN** тема меняется (другая пара bg/ink) при том же узоре и масштабе
- **THEN** строится новая плитка новыми цветами, старая остаётся в кэше под своим ключом

### Requirement: Tiling paint, decorative by construction

`paint(tile)` SHALL возвращать элемент, который повторяет плитку `TILE`×`TILE` на всю свою
площадь (последняя плитка у края обрезается), неподвижно относительно прокручиваемого
содержимого; `paint_with_tile(tile, tile_side)` SHALL делать то же с плиткой заданной стороны
(образец вдвое мельче — `px(TILE / 2.0)`), а `uv(size)` SHALL возвращать число плиток `TILE` по
осям прямоугольника. Элемент SHALL NOT иметь `id`, роли и остановки Tab: узел не попадает в
дерево доступности.

#### Scenario: A tile covers its own size

- **WHEN** `uv` зовётся с размером ровно `TILE`
- **THEN** возвращается `(1.0, 1.0)`, а с `2*TILE` по ширине и `TILE/2` по высоте — `(2.0, 0.5)`

#### Scenario: Background is not interactive

- **WHEN** экран с `paint(...)` первым слоем построен и дерево доступности снято
- **THEN** узла узора в дереве нет и цикл Tab его не обходит

### Requirement: Wallpaper behind an optional feature

Зависимость на `anvil-wallpaper` SHALL быть опциональной (фича `wallpaper` крейта `anvil-gpui`,
`optional = true`), и модуль `wallpaper` со своими тестами SHALL собираться только при включённой
фиче; по умолчанию SHALL собираться ядро без path-зависимостей на другие крейты Anvil, а `taskbar`
SHALL оставаться доступным в обеих конфигурациях. Документы SHALL пояснять, что потребитель обоев
берёт дерево репозитория целиком.

#### Scenario: Default build has no wallpaper

- **WHEN** набор собирается и тестируется без фич
- **THEN** модуля `wallpaper` в API нет, а `taskbar` и все прежние компоненты на месте и зелёны

#### Scenario: Wallpaper build has the module

- **WHEN** набор собирается с `--features wallpaper`
- **THEN** модуль `wallpaper` и его тесты присутствуют и зелёны, а `taskbar` не изменился

### Requirement: egui kit untouched, numbers stay single-sourced

Изменение SHALL NOT править `crates/anvil-ui`, `crates/anvil`, `crates/anvil-core`, корневой
workspace и его lock, версии и `HANDOFF.md`; числа плитки SHALL приходить из `anvil-wallpaper`
единственным источником, а новых цветов, ступеней движения и значков изменение SHALL NOT вводить.

#### Scenario: Old consumers untouched

- **WHEN** ветка применена
- **THEN** `git diff` по `crates/anvil-ui/**`, `crates/anvil/**`, корневому `Cargo.toml` пуст,
  а `anvil-gpui` компилируется тем же закреплённым компилятором, что до изменения
