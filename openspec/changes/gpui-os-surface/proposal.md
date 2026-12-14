# Proposal

## Why

В `gpui-kit` осознанно не вошли значок панели задач и обои (`docs/GPUI-KIT.md` §2.1, §10): они требуют
знания окон ОС и текстуры egui. Следующий слой переезда окна — экраны с фоном беседы и анимированным
значком программы — без них не собрать. Оба модуля уже есть в egui-наборе
(`crates/anvil-ui/src/{taskbar,wallpaper}.rs`), и их числа и правила зафиксированы
(`docs/WALLPAPERS.md`, тот же `WM_SETICON`/`ICON_BIG`); переносить надо механику GPUI, а не вид.

## What Changes

- Новый модуль **`taskbar`** в `anvil-gpui`: `window_handle(&Window) -> Option<isize>` и `TaskbarIcon`
  (`new(Option<isize>)`, `set(Option<&RenderImage>)`). Windows-only часть та же, что в egui: `CreateIcon`
  по BGRA-кадру, `WM_SETICON` с `ICON_BIG`, прежний `HICON` уничтожается при следующей постановке.
  Кадр — `RenderImage` GPUI, который уже BGRA, поэтому перестановки RGBA→BGRA из egui-версии не нужен.
  Вне Windows те же имена и сигнатуры — пустая реализация (`None`, no-op).
- Новый модуль **`wallpaper`** в `anvil-gpui` с теми же именами, что в egui: реэкспорт `Pattern`,
  `STRENGTH`, `TILE`, `mix`, `tile`; `image(pattern, scale, bg, ink) -> Arc<RenderImage>`,
  `title(pattern, lang)`, кэш `Tiles` с `get(scale, pattern, bg, ink)`, `uv(size)`, `paint(tile)` и
  `paint_with_tile(tile, tile_side)`. Плитка повторяется циклом по плиткам в `canvas`, потому что
  элемент `img` GPUI картинку растягивает, а не повторяет. Зависимость `anvil-wallpaper` добавлена на
  крейт `anvil-gpui` по пути, как у `anvil-ui` в корневом workspace.
- Документы в том же шаге: `docs/WALLPAPERS.md` (раздел про GPUI-клиента), `docs/GPUI-KIT.md` (§2.1 и
  новый §13). Новых цветов, ступеней движения и значков не вводится — `docs/STYLE.md`, `docs/MOTION.md`
  и `docs/ICONS.md` без правок, egui-поведение не меняется ни на бит.
- Тесты без реального рабочего стола: плитка (размер при масштабах 1.0/1.5, непрозрачность, смешение
  каналов в BGRA), `uv`, названия RU/EN, кэш `Tiles` (ключ по узору/цветам/масштабу, `Plain` — `None`) и
  пустые пути `TaskbarIcon` (без HWND Win32 не зовётся). Проверки — из папки `crates/anvil-gpui` тем же
  закреплённым компилятором, что у `gpui-kit` (stable 1.100.1).

## Capabilities

### New Capabilities

- `gpui-os-surface`: системная поверхность набора `anvil-gpui` — большой значок окна на панели задач
  (Windows) и повторяющийся узор фона (плитка `anvil-wallpaper` → `RenderImage` GPUI → `canvas`).

### Modified Capabilities

Нет: опубликованные компоненты `gpui-kit` и весь `anvil-ui` не меняются; `anvil-gpui` только дополняется
двумя модулями и зависимостью на `anvil-wallpaper`.

## Non-goals

- Перенос экранов приложения, оболочки и трея; значок exe/окна/уведомлений (`appicon`) — не здесь.
- Правки `crates/anvil-ui`, `crates/anvil`, `crates/anvil-core`, корневых `Cargo.toml`/`Cargo.lock`.
- Теги `gpui-kit-v*`, версии (`anvil-gpui` 0.1.1 остаётся), выпуск и CI; живой снимок панели задач —
  проверка интегратора на настоящем окне, а не этого модуля тестами.

## Impact

- Добавляется: `crates/anvil-gpui/crates/anvil-gpui/src/{taskbar,wallpaper}.rs`,
  `openspec/changes/gpui-os-surface/**`.
- Минимально дополняется: `crates/anvil-gpui/crates/anvil-gpui/Cargo.toml` (`anvil-wallpaper` по пути,
  `image`/`smallvec` тех же версий, что у gpui, `raw-window-handle` только на Windows) и
  `src/lib.rs` (две строки `pub mod`), lock вложенного workspace (только новые рёбра и пакет
  `anvil-wallpaper`).
- Не меняется: `crates/anvil-ui/**`, `crates/anvil/**`, `crates/anvil-core/**`, корневые манифесты и
  lock, версии, `HANDOFF.md`, `docs/STYLE.md`/`MOTION.md`/`ICONS.md`.
