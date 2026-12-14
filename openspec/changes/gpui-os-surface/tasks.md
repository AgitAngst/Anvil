# Tasks

## 0. Это изменение (проектирование)

- [x] 0.1 Изменение OpenSpec `gpui-os-surface`: `proposal.md`, `design.md`, `tasks.md`,
  спека `specs/gpui-os-surface/spec.md`
- [x] 0.2 Сверка с исходниками egui (`crates/anvil-ui/src/{taskbar,wallpaper}.rs`), крейтом
  `anvil-wallpaper` и API GPUI 0.3 (`RenderImage`/`paint_image`/`HasWindowHandle` у `Window`)

## 1. Манифесты (минимальные дополнения)

- [x] 1.1 `crates/anvil-gpui/crates/anvil-gpui/Cargo.toml`: `anvil-wallpaper` по пути (как у
  `anvil-ui`), `image 0.25` и `smallvec 1` тех же версий, что у gpui, `raw-window-handle 0.6`
  только на Windows; lock вложенного workspace обновлён только этими рёбрами
- [x] 1.2 `src/lib.rs`: две строки `pub mod taskbar;` и `pub mod wallpaper;` — больше ничего

## 2. Модули

- [x] 2.1 `taskbar`: `window_handle(&Window)` треитом по полному имени, `TaskbarIcon` с той же
  Win32-логикой, что в egui; вне Windows — те же сигнатуры и no-op
- [x] 2.2 `wallpaper`: `Pattern`/`STRENGTH`/`TILE`/`mix`/`tile` реэкспортом, `image` в BGRA,
  `title`, кэш `Tiles::get(scale, …)`, `uv`, `paint`/`paint_with_tile` циклом плиток в `canvas`
- [x] 2.3 Поведение egui не изменено ни в одном файле `anvil-ui`

## 3. Тесты без рабочего стола

- [x] 3.1 Плитка: размер при масштабах 1.0 и 1.5, непрозрачность, ярчайший пиксель по каналам
  R и B в BGRA тем же смешением, что `mix(..., STRENGTH)`
- [x] 3.2 `uv` и названия узоров RU/EN; кэш `Tiles`: `Plain` → `None`, та же тройка — тот же
  `Arc`, другой масштаб/цвет — другая плитка
- [x] 3.3 `TaskbarIcon`: разбор кадра в `icon_parts` (BGRA как есть, пустая маска), пустые пути
  при `hwnd == 0`/`None` (Win32 не зовётся)

## 4. Документы в том же шаге

- [x] 4.1 `docs/WALLPAPERS.md`: раздел «Программа на GPUI» и строка в «Что где»
- [x] 4.2 `docs/GPUI-KIT.md`: §2.1 больше не относит значок панели задач и обои к «не входит»,
  новый §13 — состав, стыковки и что не проверено
- [x] 4.3 `docs/STYLE.md`/`MOTION.md`/`ICONS.md`/`HANDOFF.md` без правок: новых цветов, движения
  и значков нет, версии не двигаются

## 5. Проверки

- [x] 5.1 Из папки `crates/anvil-gpui`, stable 1.100.1, последовательно через heavy wait/claim,
  target и журналы на E:: `fmt --check`, `clippy --workspace --all-targets -- -D warnings`,
  `test --workspace`, `build --workspace` — код 0 каждой (журналы и хэши — в отчёте)
- [x] 5.2 Не-Windows: `cfg` в `taskbar`/`wallpaper` просмотрены по коду (не-Windows заглушки с
  теми же сигнатурами, `raw-window-handle`/`windows-sys` только под `cfg(windows)`);
  сборка под Linux не гонялась — нет целевого тулчейна, исключение `docs/GPUI-KIT.md` §8 в силе
- [ ] 5.3 Живой прогон настоящим окном (значок в Alt+Tab/на панели задач, узор лентой) —
  за интегратором оболочки; точки стыковки перечислены в отчёте

## 6. Упаковка: wallpaper опциональной фичей (решение после первой проверки)

- [x] 6.1 `anvil-wallpaper` — `optional = true`, фича `wallpaper = ["dep:anvil-wallpaper", "dep:image", "dep:smallvec"]`
  выключена по умолчанию; модуль `wallpaper` и его тесты под `cfg(feature = "wallpaper")`, `taskbar` — без изменений
- [x] 6.2 Пины `image`/`raw-window-handle`/`smallvec` — точные версии из lock рабочего пространства
  (как в consumable-копии крейта), dev-зависимости `image`/`smallvec` для тестов `taskbar` без фичи
- [x] 6.3 Документы (`docs/WALLPAPERS.md`, `docs/GPUI-KIT.md` §13, спека) поясняют фичу и дерево репозитория
- [x] 6.4 Проверки обеих конфигураций через heavy: `fmt`, `clippy -D warnings`, `test --workspace --all-targets`,
  `test --features wallpaper`, `build --workspace --all-targets` в обеих — exit в журналах отчёта
